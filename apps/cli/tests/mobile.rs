//! In-process adapter contracts with synthetic profiles and no real credentials,
//! DNS, listener, external executable or network traffic.
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use wxt_host::{Mobile, MobileService};

struct Phone(Mobile);

impl Phone {
    fn open(dir: &TempDir, online: bool) -> Self {
        Self(Mobile::open(dir.path().to_owned(), online).unwrap())
    }
    fn send(&self, path: &str, body: Value) -> Value {
        let result = self.0.exchange(path, &body.to_string()).unwrap();
        serde_json::from_str(&result).unwrap()
    }
    fn state(&self) -> Value {
        self.send("/state", json!({}))
    }
    fn create(&self) -> Value {
        self.run(json!({"op":"create","text":"秋禾","grade":8}))
    }
    fn begin(&self, mut command: Value) -> u64 {
        let seq = self.state()["seq"].as_u64().unwrap() + 1;
        command["seq"] = json!(seq);
        let state = self.send("/run", command.clone());
        assert_eq!(state["seq"], seq);
        assert_eq!(state["busy"], true);
        assert!(self.0.exchange("/run", &command.to_string()).is_err());
        seq
    }
    fn until(&self, path: &str, ready: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(8);
        loop {
            let v = self.send(path, json!({}));
            if ready(&v) {
                return v;
            }
            assert!(Instant::now() < end, "no progress on {path}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn settled(&self) -> Value {
        self.until("/state", |s| s["busy"] == false)["view"].take()
    }
    fn delivered(&self) -> Value {
        let s = self.until("/state", |s| {
            s["delivery"].is_object() || s["busy"] == false
        });
        assert!(s["delivery"]["answer"].is_string(), "expected a delivery");
        s
    }
    fn run(&self, command: Value) -> Value {
        let seq = self.begin(command);
        let s = self.until("/state", |s| {
            s["delivery"].is_object() || s["busy"] == false
        });
        if s["delivery"].is_object() {
            self.send("/ack", json!(seq));
        }
        self.settled()
    }
    fn request(&self) -> Value {
        let event = self.until("/poll", |v| v["request"].is_object());
        let repeat = self.send("/poll", json!({}));
        assert_eq!(repeat["active"], event["active"]);
        assert_eq!(event["active"], event["request"]["id"]);
        assert!(repeat["request"].is_null());
        event
    }
}

#[test]
fn local_snapshots_never_ship_steps_as_student_text_and_reject_stale_references() {
    let dir = tempfile::tempdir().unwrap();
    let p = Phone::open(&dir, false);
    assert!(Mobile::open(dir.path().to_owned(), false).is_err());
    assert!(Mobile::open("relative".into(), false).is_err());
    assert!(p.0.exchange("/pair", r#""""#).is_err());
    assert!(
        p.0.exchange("/run", r#"{"seq":1,"op":"ask","key":"not-accepted"}"#)
            .is_err()
    );
    assert_eq!(p.state()["view"]["mode"], "offline");
    let examples = p.create()["examples"].take();
    p.run(json!({"op":"record"}));
    let v = p.run(json!({"op":"ask","text":examples[4]}));
    let turn = &v["turns"][0];
    assert_eq!(turn["exploration"]["states"].as_array().unwrap().len(), 6);
    let r = json!({"source":turn["explorationId"],"state":"t8-2"});
    let child = p.run(json!({"op":"branch","text":examples[5]}));
    assert_eq!(child["depth"], 1);
    assert_eq!(
        child["turns"][0]["exploration"]["states"]
            .as_array()
            .unwrap()
            .len(),
        14
    );
    let follow = json!({"op":"ask","text":"这一步面积变成多少？","reference":r});
    assert_eq!(p.run(follow.clone())["referenceRejected"], true);
    assert_eq!(p.run(json!({"op":"back"}))["depth"], 0);
    let v = p.run(follow.clone());
    assert_eq!(v["turns"][1]["reference"]["state"], "t8-2");
    assert!(
        v["turns"][1]["answer"]
            .as_str()
            .unwrap()
            .contains("6 平方格")
    );
    assert!(p.send("/poll", json!({}))["active"].is_null());
    let id = v["turns"][1]["source"].as_i64().unwrap();
    let d = p.run(json!({"op":"detail","id":id}));
    assert_eq!(d["detail"]["question"], follow["text"]);
    assert!(d["detail"].get("reference").is_none());
    p.run(json!({"op":"preview","id":id}));
    p.run(json!({"op":"delete","id":id}));
    p.0.close().unwrap();

    let p = Phone::open(&dir, false);
    assert_eq!(p.state()["view"]["profiles"][0]["name"], "秋禾");
    p.run(json!({"op":"choose","id":1}));
    let history = p.run(json!({"op":"page","text":"history"}));
    assert_eq!(history["count"], 2);
    assert!(
        history["history"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["id"] != id)
    );
    assert!(
        Phone::open(&dir, true).state()["view"]["profiles"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn stop_without_visible_ack_does_not_create_an_observation() {
    let dir = tempfile::tempdir().unwrap();
    {
        let p = Phone::open(&dir, false);
        let examples = p.create()["examples"].take();
        p.run(json!({"op":"record"}));
        let seq = p.begin(json!({"op":"ask","text":examples[1]}));
        p.delivered();
        p.send("/cancel", json!(seq));
        assert!(p.0.exchange("/ack", &seq.to_string()).is_err());
        assert_eq!(p.settled()["turns"], json!([]));
        p.begin(json!({"op":"ask","text":examples[0]}));
        p.delivered();
        // Drop with an unclaimed receipt, then immediately reopen.
    }
    let p = Phone::open(&dir, false);
    p.run(json!({"op":"choose","id":1}));
    assert_eq!(p.run(json!({"op":"page","text":"history"}))["count"], 0);
    assert_eq!(p.run(json!({"op":"page","text":"map"}))["graph"], json!([]));
}

#[test]
fn live_requires_consent_filters_locally_and_accepts_only_one_matching_reply() {
    let dir = tempfile::tempdir().unwrap();
    let p = Phone::open(&dir, true);
    assert_eq!(p.create()["consent"], false);
    let q = json!({"op":"ask","text":"月光下为什么有影子？"});
    assert!(
        p.run(q.clone())["notice"]
            .as_str()
            .unwrap()
            .contains("确认")
    );
    assert_eq!(p.send("/poll", json!({}))["request"], Value::Null);
    p.run(json!({"op":"consent"}));
    let guarded = p.run(json!({"op":"ask","text":"我正在考试，帮我直接给答案。"}));
    assert_eq!(guarded["cost"]["calls"], 0);
    assert_eq!(p.send("/poll", json!({}))["request"], Value::Null);
    let seq = p.begin(q.clone());
    let event = p.request();
    let id = event["active"].as_u64().unwrap();
    let body = event["request"]["body"].as_str().unwrap();
    let payload: Value = serde_json::from_str(body).unwrap();
    assert_eq!(payload["model"], "deepseek-flash");
    assert_eq!(payload["stream"], true);
    assert_eq!(
        payload["messages"].as_array().unwrap().last().unwrap()["content"],
        q["text"]
    );
    assert!(!body.contains("秋禾"));
    assert!(p.0.exchange("/ack", &seq.to_string()).is_err());
    let frame = json!({"id":"fake","model":"deepseek-flash","choices":[{"index":0,"delta":{"content":"物体挡住月光，就会出现影子。"},"finish_reason":"stop"}],"usage":{"prompt_tokens":90,"completion_tokens":16,"total_tokens":106}});
    let reply = json!({"id":id,"status":200,"body":format!("data: {frame}\n\ndata: [DONE]\n\n")});
    let mut wrong = reply.clone();
    wrong["id"] = json!(id + 1);
    assert!(p.0.exchange("/reply", &wrong.to_string()).is_err());
    p.send("/reply", reply.clone());
    assert!(p.0.exchange("/reply", &reply.to_string()).is_err());
    assert_eq!(
        p.delivered()["delivery"]["answer"],
        "物体挡住月光，就会出现影子。"
    );
    p.send("/ack", json!(seq));
    let v = p.settled();
    assert_eq!(v["turns"][0]["question"], q["text"]);
    assert_eq!(v["cost"]["calls"], 1);
    p.run(json!({"op":"profiles"}));
    assert_eq!(p.run(json!({"op":"choose","id":1}))["consent"], false);
}

#[test]
fn cancel_blocks_claim_and_old_replies_cannot_feed_a_reopened_host() {
    let dir = tempfile::tempdir().unwrap();
    let q = json!({"op":"ask","text":"月光下为什么有影子？"});
    let p = Phone::open(&dir, true);
    p.create();
    p.run(json!({"op":"consent"}));
    let first = p.begin(q.clone());
    p.send("/cancel", json!(first));
    assert_eq!(p.send("/poll", json!({}))["request"], Value::Null);
    p.settled();
    let seq = p.begin(q.clone());
    let old = p.request()["active"].take();
    p.send("/cancel", json!(seq));
    assert_eq!(p.send("/poll", json!({}))["active"], Value::Null);
    assert_eq!(p.settled()["turns"], json!([]));
    p.0.close().unwrap();
    let p = Phone::open(&dir, true);
    p.run(json!({"op":"choose","id":1}));
    p.run(json!({"op":"consent"}));
    p.begin(q);
    let active = p.request()["active"].take();
    assert_ne!(active, old);
    let delayed = json!({"id":old,"status":200,"body":"late"});
    assert!(p.0.exchange("/reply", &delayed.to_string()).is_err());
    assert_eq!(p.send("/poll", json!({}))["active"], active);
    p.0.close().unwrap();
}

#[test]
fn changing_limits_does_not_reset_charges_or_cross_into_the_replay_ledger() {
    let dir = tempfile::tempdir().unwrap();
    let enter = |count, fen| Mobile::open_with_limits(dir.path().into(), true, count, fen);
    for (n, c) in [(0, 1), (1001, 1), (1, 0), (1, 10001)] {
        assert!(enter(n, c).is_err());
    }
    let p = Phone(enter(1, 100).unwrap());
    assert_eq!(
        p.state()["view"]["limits"],
        json!({"maxRequests":1,"budgetFen":100})
    );
    p.create();
    p.run(json!({"op":"consent"}));
    let q = json!({"op":"ask","text":"月光下为什么有影子？"});
    p.begin(q.clone());
    let id = p.request()["active"].take();
    // A failed transfer with unknown charges is held for accounting.
    p.send("/reply", json!({"id":id,"status":0,"body":""}));
    assert_eq!(p.settled()["cost"]["remaining"], 0);
    p.0.close().unwrap();
    let p = Phone::open(&dir, true);
    assert_eq!(p.run(json!({"op":"choose","id":1}))["cost"]["remaining"], 0);
    p.run(json!({"op":"consent"}));
    let blocked = p.run(q);
    assert!(blocked["notice"].as_str().unwrap().contains("额度不足"));
    assert_eq!(p.send("/poll", json!({}))["request"], Value::Null);
    p.0.close().unwrap();
    let p = Phone(enter(3, 200).unwrap());
    let v = p.run(json!({"op":"choose","id":1}));
    assert_eq!(v["cost"]["remaining"], 2);
    assert_eq!(v["cost"]["pending"], 1);
    let replay = Phone::open(&dir, false);
    assert_eq!(
        replay.state()["view"]["limits"],
        json!({"maxRequests":60,"budgetFen":100})
    );
}

#[test]
fn learning_evidence_and_discovery_stay_with_the_opted_in_profile() {
    let dir = tempfile::tempdir().unwrap();
    let p = Phone::open(&dir, false);
    let sample = p.create()["examples"].take();
    assert_eq!(p.run(json!({"op":"adapt","text":"on"}))["adapt"], false);
    p.run(json!({"op":"record"}));
    assert_eq!(p.run(json!({"op":"adapt","text":"on"}))["adapt"], true);
    p.run(json!({"op":"setting","text":"extend"}));
    for index in 0..3 {
        let v = p.run(json!({"op":"ask","text":sample[index]}));
        assert_eq!(v["offer"].is_object(), index == 2);
    }
    let map = p.run(json!({"op":"page","text":"map"}));
    assert!(!map["graph"].as_array().unwrap().is_empty());
    assert_eq!(map["offer"]["sources"], json!([1, 2]));
    let branch = p.run(json!({"op":"open"}));
    assert_eq!(branch["depth"], 1);
    let detail = p.run(json!({"op":"detail","id":4}));
    assert_eq!(detail["detail"]["suggested"], true);
    p.run(json!({"op":"profiles"}));
    let other = p.run(json!({"op":"create","grade":5,"text":"春禾"}));
    assert_eq!(other["recording"], false);
    assert_eq!(other["adapt"], false);
    assert_eq!(p.run(json!({"op":"page","text":"map"}))["graph"], json!([]));
    let missing = p.run(json!({"op":"detail","id":4}));
    assert!(missing.get("detail").is_none());
    p.run(json!({"op":"profiles"}));
    p.run(json!({"op":"choose","id":1}));
    p.run(json!({"op":"detail","id":1}));
    p.run(json!({"op":"quote","id":1}));
    let history = p.run(json!({"op":"page","text":"history"}));
    assert_eq!(history["count"], 4);
    let map = p.run(json!({"op":"page","text":"map"}));
    // Quoting preserves the observation, but withdraws independent credit.
    assert!(map["graph"].as_array().unwrap().iter().any(|node| {
        node["traces"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == 1 && t["label"] == "按引用或转述保留")
    }));
    p.run(json!({"op":"detail","id":1}));
    p.run(json!({"op":"preview","id":1}));
    p.run(json!({"op":"delete","id":1}));
    let map = p.run(json!({"op":"page","text":"map"}));
    assert!(map["graph"].as_array().unwrap().iter().all(|node| {
        node["traces"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["id"] != 1)
    }));
}

#[test]
fn provider_cannot_echo_a_split_key_like_string_into_history() {
    let dir = tempfile::tempdir().unwrap();
    let p = Phone::open(&dir, true);
    p.create();
    p.run(json!({"op":"record"}));
    p.run(json!({"op":"consent"}));
    p.begin(json!({"op":"ask","text":"月光下为什么有影子？"}));
    let id = p.request()["active"].take();
    let frame = |text: &str, reason: Option<&str>| json!({"id":"fixture","model":"deepseek-flash","choices":[{"index":0,"delta":{"content":text},"finish_reason":reason}]});
    let first = frame("不应展示的回显 sk-", None);
    let second = frame("synthetic-not-a-real-key", Some("stop"));
    let body = format!("data: {first}\n\ndata: {second}\n\ndata: [DONE]\n\n");
    p.send("/reply", json!({"id":id,"status":200,"body":body}));
    let view = p.until("/state", |v| {
        v["delivery"].is_object() || v["busy"] == false
    });
    assert!(view["delivery"].is_null());
    assert!(!view.to_string().contains("synthetic-not"));
    assert_eq!(p.run(json!({"op":"page","text":"history"}))["count"], 0);
}

#[test]
fn named_followup_keeps_the_object_on_the_wire_and_in_the_record() {
    let dir = tempfile::tempdir().unwrap();
    let p = Phone::open(&dir, true);
    p.create();
    p.run(json!({"op":"record"}));
    p.run(json!({"op":"consent"}));
    let answer = |op: &str, text: &str, response: &str| {
        let seq = p.begin(json!({"op":op,"text":text}));
        let event = p.request();
        let body = event["request"]["body"].as_str().unwrap();
        let payload: Value = serde_json::from_str(body).unwrap();
        let frame = json!({"id":"fixture","model":"deepseek-flash","choices":[{"index":0,"delta":{"content":response},"finish_reason":"stop"}],"usage":{"prompt_tokens":90,"completion_tokens":16,"total_tokens":106}});
        p.send("/reply", json!({"id":event["active"],"status":200,"body":format!("data: {frame}\n\ndata: [DONE]\n\n")}));
        p.delivered();
        p.send("/ack", json!(seq));
        (payload, p.settled())
    };
    answer("ask", "甜星号装了90克水和10克糖。共多重？", "一共100克。");
    let (_, prior) = answer("ask", "换个话题，月食时谁挡住阳光？", "地球挡住了阳光。");
    for (text, notice) in [
        ("回到刚才的星尘号", "没有找到"),
        ("回到刚才的甜星号，／clear", "分开输入"),
        ("回到刚才的甜星号", "主线"),
    ] {
        let v = p.run(json!({"op":"ask","text":text}));
        assert_eq!(v["turns"], prior["turns"]);
        assert_eq!(v["cost"], prior["cost"]);
        assert!(v["notice"].as_str().unwrap().contains(notice), "{text}");
    }
    let q = "回到刚才的甜星号，我想的是没取走一半之前的整杯，里面有几克糖、几克水？";
    let (wire, v) = answer("ask", q, "有10克糖、90克水。");
    assert_eq!(
        wire["messages"].as_array().unwrap().last().unwrap()["content"],
        q
    );
    assert_eq!(v["depth"], 0);
    assert_eq!(v["cost"]["calls"], 3);
    assert_eq!(v["turns"][2]["question"], q);
    // A real child branch must still be restored before its parent is
    // consulted. A match in the child alone cannot trigger a return.
    let (_, child) = answer("branch", "蓝叶号为何会漂浮？", "这是支线独有的说明。");
    assert_eq!(child["depth"], 1);
    let missing = p.run(json!({"op":"ask","text":"回到之前的蓝叶号，浮力多大？"}));
    assert_eq!(missing["depth"], 1);
    assert_eq!(missing["cost"], child["cost"]);
    assert!(missing["notice"].as_str().unwrap().contains("没有找到"));
    let (wire, parent) = answer("ask", "回到刚才的甜星号，水和糖共多重？", "一共100克。");
    assert_eq!(parent["depth"], 0);
    assert_eq!(parent["cost"]["calls"], 5);
    assert!(!wire.to_string().contains("蓝叶号"));
    assert!(!wire.to_string().contains("支线独有"));
    let id = &v["turns"][2]["source"];
    let detail = p.run(json!({"op":"detail","id":id}));
    assert_eq!(detail["detail"]["question"], q);
}

#[test]
fn mobile_service_supports_anthropic_gemini_openai_compat_and_local_loopback() {
    let dir = tempfile::tempdir().unwrap();
    // Reject non-loopback local URL and insecure remote URL.
    assert!(
        Mobile::open_service(
            dir.path().to_owned(),
            MobileService {
                provider: "local".into(),
                model: Some("qwen2.5:7b".into()),
                base_url: Some("http://192.168.1.9:11434/v1".into()),
                max_requests: None,
                budget_fen: None,
                max_tokens: None,
            }
        )
        .is_err()
    );
    assert!(
        Mobile::open_service(
            dir.path().to_owned(),
            MobileService {
                provider: "openai-compat".into(),
                model: Some("qwen-plus".into()),
                base_url: Some("http://dashscope.aliyuncs.com/compatible-mode/v1".into()),
                max_requests: None,
                budget_fen: None,
                max_tokens: None,
            }
        )
        .is_err()
    );

    // 1. Anthropic Claude Messages API
    let p = Phone(
        Mobile::open_service(
            dir.path().to_owned(),
            MobileService {
                provider: "anthropic".into(),
                model: Some("claude-haiku-4-5".into()),
                base_url: None,
                max_requests: Some(20),
                budget_fen: Some(200),
                max_tokens: None,
            },
        )
        .unwrap(),
    );
    let state = p.state()["view"].take();
    assert_eq!(state["service"]["kind"], "anthropic");
    assert_eq!(state["service"]["host"], "api.anthropic.com");
    assert_eq!(state["service"]["pricing"], "estimated");
    p.create();
    p.run(json!({"op":"consent"}));
    let seq = p.begin(json!({"op":"ask","text":"月光下为什么有影子？"}));
    let event = p.request();
    let payload: Value = serde_json::from_str(event["request"]["body"].as_str().unwrap()).unwrap();
    assert_eq!(payload["model"], "claude-haiku-4-5");
    assert!(payload["system"].is_string());
    let sse = concat!(
        "event: message_start\n",
        "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_t1\",\"role\":\"assistant\",\"usage\":{\"input_tokens\":80,\"output_tokens\":1}}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"物体挡住月光，就会在另一侧形成影子。\"}}\n\n",
        "event: message_delta\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":16}}\n\n",
        "event: message_stop\n",
        "data: {\"type\":\"message_stop\"}\n\n"
    );
    p.send("/reply", json!({"id":event["active"],"status":200,"body":sse}));
    p.delivered();
    p.send("/ack", json!(seq));
    let v = p.settled();
    assert_eq!(v["cost"]["calls"], 1);
    p.0.close().unwrap();

    // 2. Local loopback model shares the same formal profile directory without mixing with replay!
    let p = Phone(
        Mobile::open_service(
            dir.path().to_owned(),
            MobileService {
                provider: "local".into(),
                model: Some("qwen2.5:7b".into()),
                base_url: Some("http://127.0.0.1:11434/v1".into()),
                max_requests: Some(10),
                budget_fen: Some(100),
                max_tokens: Some(100_000),
            },
        )
        .unwrap(),
    );
    let init = p.state()["view"].take();
    assert_eq!(init["service"]["kind"], "local");
    assert_eq!(init["service"]["localModel"], true);
    assert_eq!(init["service"]["requiresKey"], false);
    assert_eq!(init["service"]["pricing"], "local-free");
    assert_eq!(init["profiles"][0]["name"], "秋禾");
    p.run(json!({"op":"choose","id":1}));
    p.run(json!({"op":"consent"}));
    let seq = p.begin(json!({"op":"ask","text":"为什么冰会浮在水面上？"}));
    let event = p.request();
    let local_sse = "data: {\"id\":\"local-1\",\"model\":\"qwen2.5:7b\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"因为冰的密度比液态水小，受到的浮力足以托起它。\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
    p.send("/reply", json!({"id":event["active"],"status":200,"body":local_sse}));
    p.delivered();
    p.send("/ack", json!(seq));
    let v = p.settled();
    assert_eq!(v["cost"]["calls"], 1);
    assert_eq!(v["cost"]["paid"], "¥0.000000");
    assert_eq!(v["cost"]["pricing"], "local-free");
    p.0.close().unwrap();

    // 3. Google Gemini native API
    let p = Phone(
        Mobile::open_service(
            dir.path().to_owned(),
            MobileService {
                provider: "gemini".into(),
                model: Some("gemini-2.5-flash".into()),
                base_url: None,
                max_requests: None,
                budget_fen: None,
                max_tokens: None,
            },
        )
        .unwrap(),
    );
    p.run(json!({"op":"choose","id":1}));
    p.run(json!({"op":"consent"}));
    let seq = p.begin(json!({"op":"ask","text":"为什么天空是蓝色的？"}));
    let event = p.request();
    let payload: Value = serde_json::from_str(event["request"]["body"].as_str().unwrap()).unwrap();
    assert!(payload["systemInstruction"].is_object());
    assert_eq!(payload["contents"][0]["role"], "user");
    let gem_sse = "data: {\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"大气更容易散射波长较短的蓝光。\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":90,\"candidatesTokenCount\":14}}\n\n";
    p.send("/reply", json!({"id":event["active"],"status":200,"body":gem_sse}));
    p.delivered();
    p.send("/ack", json!(seq));
    let v = p.settled();
    assert_eq!(v["cost"]["calls"], 1);
    assert_eq!(v["service"]["kind"], "gemini");
    p.0.close().unwrap();
}
