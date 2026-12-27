//! Offline host for M0. No API key, network, persistent history or real student input.
use std::{
    error::Error,
    io::{self, Write},
    sync::Arc,
};
use wxt_domain::{AttemptId, Phase, StudentProfile, Usage};
use wxt_engine::{
    Config, Engine, EngineHandle,
    ledger::{AttemptState, Limit, ProfileRepository, UsageLedger},
    provider::ModelProvider,
};
use wxt_local::SqliteStore;
use wxt_model::{Gate, MockModel, ReplayModel, Scenario};

const QUESTION: &str = "月光也能照出影子吗？";

pub async fn run(cancel: bool) -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(SqliteStore::open(dir.path())?);
    let model: Arc<dyn ModelProvider>;
    let mut pause = None;
    if cancel {
        let (scenario, gate) = Scenario::answer(
            "这段已取消的回答不应展示。",
            Usage {
                input_tokens: 48,
                output_tokens: 14,
                cost_micros: 1,
            },
        )
        .ignore_cancel()
        .pause();
        model = Arc::new(MockModel::new([scenario]));
        pause = Some(gate);
    } else {
        model = Arc::new(
            ReplayModel::from_json(include_str!("../../../evals/fixtures/moon.json"))
                .map_err(|_| "内置模型样本无效")?,
        );
    }
    let profile = db
        .save_profile(StudentProfile {
            id: "demo-student".into(),
            nickname: "小禾".to_owned(),
            grade: 6,
            language: "zh-CN".to_owned(),
            version: 1,
        })
        .await?;
    let engine = Engine::start_with_namespace(
        model,
        db.clone(),
        Config {
            account_limit: Limit {
                max_cost_micros: 10,
                max_requests: 1,
                max_tokens: 8192,
            },
            ..Config::default()
        },
        "demo".to_owned(),
    )?;
    let result = exercise(&engine.handle, profile, pause).await;
    // A cancelled turn can finish before usage arrives. Drain before reading
    // the original attempt, even if its session has already closed.
    let report = match engine
        .shutdown()
        .await
        .map_err(Box::<dyn Error>::from)
        .and(result)
    {
        Ok(attempt) => print_usage(&db, attempt, cancel).await,
        Err(error) => Err(error),
    };
    let db = Arc::try_unwrap(db).map_err(|_| "数据库仍被占用")?;
    db.shutdown().await?;
    dir.close()?;
    report
}

async fn exercise(
    cli: &EngineHandle,
    profile: StudentProfile,
    pause: Option<Arc<Gate>>,
) -> Result<AttemptId, Box<dyn Error>> {
    let session = cli.open(profile).await?;
    let mut out = io::stdout();
    writeln!(out, "问星图 · M0 离线回放（合成样例）\n\n小禾　{QUESTION}")?;
    let mut ticket = cli.ask(&session, QUESTION).await?;
    if let Some(gate) = pause {
        tokio::select! {
            _ = gate.started() => ticket.cancel(),
            _ = ticket.wait_finished() => return Err("未进入模拟调用".into()),
        }
        let status = ticket.wait_finished().await?;
        gate.release();
        if status.phase != Phase::Cancelled || cli.claim(&ticket.answer).await.is_ok() {
            return Err("撤销展示许可失败".into());
        }
        cli.close(&session).await?;
        return Ok(ticket.attempt);
    }
    let status = ticket.wait_ready().await?;
    if status.phase != Phase::Ready {
        return Err(format!("回答不可用 {:?}", status.error).into());
    }
    let answer = cli.claim(&ticket.answer).await?;
    let written = write_answer(&mut out, &answer);
    let receipt = answer.receipt(written.as_ref().ok().copied());
    drop(answer);
    let status = cli.confirm(receipt).await?;
    written?;
    if status.phase != Phase::Completed {
        return Err("本轮未完整写出".into());
    }
    cli.close(&session).await?;
    Ok(ticket.attempt)
}

async fn print_usage(
    db: &SqliteStore,
    attempt: AttemptId,
    cancel: bool,
) -> Result<(), Box<dyn Error>> {
    let record = db.get(attempt).await?.ok_or("未找到本轮用量")?;
    if record.state != AttemptState::Settled {
        return Err("本次用量待核对".into());
    }
    let usage = record.actual.ok_or("缺少模拟用量")?;
    let outcome = if cancel {
        "已取消 · 回答写出 0 字节 · 迟到用量已核对"
    } else {
        "已确认展示"
    };
    writeln!(
        io::stdout(),
        "\n{outcome} · 1 次模拟调用 · 输入 {} / 输出 {} Token · 无实际费用",
        usage.input_tokens,
        usage.output_tokens
    )?;
    Ok(())
}

pub(crate) fn write_answer(
    out: &mut impl Write,
    delivery: &wxt_engine::Delivery,
) -> io::Result<usize> {
    write!(out, "老师　")?;
    let mut n = 0;
    for ch in delivery.body.chars() {
        if delivery.stop_requested() {
            break;
        }
        write!(out, "{ch}")?;
        n += ch.len_utf8();
    }
    writeln!(out)?;
    out.flush()?;
    Ok(n)
}
