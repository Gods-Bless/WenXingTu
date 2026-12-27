//! Private, two-step transfers. A preview never exports a file or applies an import.
//! Only a matching immediately following confirmation consumes the snapshot.
use super::*;
use std::{
    fs::{Metadata, OpenOptions},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};
use wxt_local::archive::{ImportPreview, ImportTarget, MAX_ARCHIVE_BYTES};

const PATH_ERROR: &str = "请使用可信本机目录中的普通文件路径，不能使用链接或设备路径。";
const READ_ERROR: &str = "无法读取知识包，请检查文件、权限和路径。";
const WRITE_ERROR: &str = "无法写入知识包，请检查目录权限和剩余空间。";
const EXISTS: &str = "目标文件已存在，不会覆盖。请另选文件名。";
const LIMIT: &str = "知识包为空或超过 32 MiB 上限，未执行操作。";
const CHANGED: &str = "知识包、路径或当前档案已变化，请重新预览。";
const HELP: &str = "/export 文件路径　导出当前档案\n/import 文件路径　合并同一档案，空库可直接导入\n/import new 文件路径　新建独立档案\n/import as 昵称 文件路径　新建并使用本机昵称\n路径可含空格。确认前请核对预览，输入其他命令即取消。";

enum Action {
    Export(i64),
    Import(Box<ImportPreview>),
}

// Not Debug or Clone. The archive holds private student text.
pub(super) struct Pending {
    selected: Option<StudentId>,
    action: Action,
    file: ArchivePath,
    bytes: Vec<u8>,
}

struct ArchivePath {
    path: PathBuf,
    directory: Metadata,
}

fn link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    meta.is_symlink()
}

fn same_entry(a: &Metadata, b: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (a.dev(), a.ino()) == (b.dev(), b.ino())
    }
    #[cfg(not(unix))]
    {
        // File identifiers are unavailable on stable Rust here. Compare
        // creation times in addition to canonical path and content checks.
        a.created().ok() == b.created().ok()
    }
}

fn ambiguous(s: &str) -> bool {
    s.chars().any(|ch|ch.is_control() || matches!(ch,'\u{200b}'..='\u{200f}'|'\u{2028}'..='\u{202e}'|'\u{2060}'..='\u{2069}'|'\u{feff}'))
}

impl ArchivePath {
    fn resolve(raw: &str) -> Result<Self, &'static str> {
        let raw = raw
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(raw);
        if raw.is_empty()
            || ambiguous(raw)
            || raw.starts_with("//")
            || raw.ends_with('/')
            || raw.contains('"')
        {
            return Err(PATH_ERROR);
        }
        let path = Path::new(raw);
        #[cfg(windows)]
        {
            use std::path::{Component, Prefix};
            // Avoid UNC, device namespaces, alternate streams and DOS device
            // names, even when they are followed by a normal-looking suffix.
            if raw.starts_with('\\') || raw.ends_with('\\') {
                return Err(PATH_ERROR);
            }
            for part in path.components() {
                match part {
                    Component::Prefix(p) if !matches!(p.kind(), Prefix::Disk(_)) => {
                        return Err(PATH_ERROR);
                    }
                    Component::Normal(name) => {
                        let component = name.to_string_lossy();
                        let stem = component
                            .split('.')
                            .next()
                            .unwrap_or_default()
                            .trim_end()
                            .to_ascii_uppercase();
                        if component.contains(':')
                            || component.ends_with([' ', '.'])
                            || matches!(
                                stem.as_str(),
                                "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
                            )
                            || ["COM", "LPT"].iter().any(|prefix| {
                                stem.strip_prefix(prefix).is_some_and(|n| {
                                    n.len() == 1 && n.as_bytes()[0].is_ascii_digit()
                                })
                            })
                        {
                            return Err(PATH_ERROR);
                        }
                    }
                    _ => (),
                }
            }
        }
        let name = path.file_name().ok_or(PATH_ERROR)?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let directory = parent.symlink_metadata().map_err(|_| PATH_ERROR)?;
        if !directory.is_dir() || link(&directory) {
            return Err(PATH_ERROR);
        }
        let path = parent.canonicalize().map_err(|_| PATH_ERROR)?.join(name);
        if ambiguous(&path.to_string_lossy()) {
            return Err(PATH_ERROR);
        }
        Ok(Self { path, directory })
    }

    fn parent(&self) -> Result<&Path, &'static str> {
        let dir = self.path.parent().ok_or(PATH_ERROR)?;
        let meta = dir.symlink_metadata().map_err(|_| CHANGED)?;
        if !meta.is_dir()
            || link(&meta)
            || !same_entry(&self.directory, &meta)
            || dir.canonicalize().map_err(|_| CHANGED)? != dir
        {
            return Err(CHANGED);
        }
        Ok(dir)
    }

    fn vacant(&self) -> Result<(), &'static str> {
        match self.path.symlink_metadata() {
            Ok(_) => Err(EXISTS),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(_) => Err(WRITE_ERROR),
        }
    }

    fn read(&self) -> Result<Vec<u8>, &'static str> {
        self.parent()?;
        let before = self.path.symlink_metadata().map_err(|_| READ_ERROR)?;
        check_file(&before)?;
        let mut opts = OpenOptions::new();
        opts.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
            opts.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        }
        let file = opts.open(&self.path).map_err(|_| READ_ERROR)?;
        let opened = file.metadata().map_err(|_| READ_ERROR)?;
        check_file(&opened)?;
        if !same_entry(&before, &opened) {
            return Err(CHANGED);
        }
        let mut bytes = Vec::with_capacity(opened.len() as usize);
        file.take(MAX_ARCHIVE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| READ_ERROR)?;
        if bytes.len() as u64 != opened.len() {
            return Err(CHANGED);
        }
        Ok(bytes)
    }

    fn write(&self, bytes: &[u8]) -> Result<(), &'static str> {
        if bytes.is_empty() || bytes.len() > MAX_ARCHIVE_BYTES {
            return Err(LIMIT);
        }
        let dir = self.parent()?;
        self.vacant()?;
        let mut builder = tempfile::Builder::new();
        builder.prefix(".wxt-").suffix(".partial");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(std::fs::Permissions::from_mode(0o600));
        }
        let mut temp = builder.tempfile_in(dir).map_err(|_| WRITE_ERROR)?;
        temp.write_all(bytes).map_err(|_| WRITE_ERROR)?;
        temp.as_file().sync_all().map_err(|_| WRITE_ERROR)?;
        self.parent()?;
        temp.persist_noclobber(&self.path).map_err(|e| {
            if e.error.kind() == ErrorKind::AlreadyExists {
                EXISTS
            } else {
                WRITE_ERROR
            }
        })?;
        #[cfg(unix)]
        {
            std::fs::File::open(dir)
                .and_then(|d| d.sync_all())
                .map_err(|_| "知识包已写入，目录同步未确认，请检查文件。")?;
        }
        Ok(())
    }
}

fn check_file(meta: &Metadata) -> Result<(), &'static str> {
    if !meta.is_file() || link(meta) {
        return Err(PATH_ERROR);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return Err(PATH_ERROR);
        }
        if meta.mode() & 0o077 != 0 {
            return Err("知识包可被其他用户访问。请先检查归属，再将文件权限设为 600。");
        }
    }
    if !(1..=MAX_ARCHIVE_BYTES as u64).contains(&meta.len()) {
        return Err(LIMIT);
    }
    Ok(())
}
fn head(s: &str) -> (&str, &str) {
    let (word, rest) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
    (word, rest.trim_start())
}

fn syntax(word: &str) -> String {
    word.chars()
        .map(|c| {
            match c {
                '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
                _ => c,
            }
            .to_ascii_lowercase()
        })
        .collect()
}

fn target<'a>(
    selected: Option<&StudentId>,
    args: &'a str,
) -> Result<(ImportTarget, &'a str), &'static str> {
    let (op, rest) = head(args);
    match syntax(op).as_str() {
        "new" => Ok((ImportTarget::New, rest)),
        "as" => {
            let (alias, path) = head(rest);
            if !nickname(alias) {
                return Err("请给新档案指定 1 到 12 个汉字或字母的昵称。");
            }
            Ok((ImportTarget::NewAs(alias.into()), path))
        }
        _ => Ok((
            selected
                .cloned()
                .map_or(ImportTarget::New, ImportTarget::Existing),
            args,
        )),
    }
}

// Keep disk I/O and copying large files off the host's current-thread runtime.
async fn disk<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, &'static str> + Send + 'static,
) -> Result<T, &'static str> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| "本机文件操作中断，请核对文件后重新预览。")?
}

impl Host {
    fn selected_student(&self) -> Option<StudentId> {
        self.chat.as_ref().map(|c| c.student.id.clone())
    }

    async fn preview_file(&self, command: &str, args: &str) -> Result<Pending, String> {
        let selected = self.selected_student();
        let test = self.opt.offline();
        let source = if test { "离线回放" } else { "个人档案" };
        if command == "/export" {
            let student = &self.chat.as_ref().ok_or("请先选择要导出的档案。")?.student;
            let file = ArchivePath::resolve(args)?;
            file.vacant()?;
            // Freeze the metadata at preview. An unchanged export must compare
            // byte-for-byte even if the user confirms several seconds later.
            let exported_at = i64::try_from(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|_| "本机时间无效，未生成预览。")?
                    .as_secs(),
            )
            .map_err(|_| "本机时间无效，未生成预览。")?;
            let bytes = self
                .db
                .export_archive_at(student.id.clone(), test, exported_at)
                .await
                .map_err(|e| e.to_string())?;
            if bytes.is_empty() || bytes.len() > MAX_ARCHIVE_BYTES {
                return Err(LIMIT.into());
            }
            println!(
                "导出预览 · {source} · {} · {} 字节 · 快照时间 {exported_at}（Unix 秒）\n文件　{}",
                student.nickname,
                bytes.len(),
                file.path.display()
            );
            println!(
                "明文 JSON 将包含档案、偏好、已保存的问答、学习依据与删除标记。谁能读文件，谁就能看到内容。请只保存到本人私有目录。"
            );
            println!(
                "不含密钥、用量账本或临时对话。此后删除本机记录不会擦除已导出的副本。确认请输入 /export confirm 。"
            );
            Ok(Pending {
                selected,
                action: Action::Export(exported_at),
                file,
                bytes,
            })
        } else {
            let (target, path) = target(selected.as_ref(), args)?;
            if path.is_empty() {
                return Err(HELP.into());
            }
            let file = ArchivePath::resolve(path)?;
            let (file, bytes) = disk(move || file.read().map(|b| (file, b))).await?;
            let preview = self
                .db
                .preview_import(target, bytes.clone())
                .await
                .map_err(|e| e.to_string())?;
            if preview.replay != test {
                return Err("离线回放包和个人知识包不能混用，请切换到对应模式。".into());
            }
            if !nickname(&preview.nickname) {
                return Err("包内档案昵称无效，未导入。".into());
            }
            println!(
                "导入预览 · {source} · {}档案 {} · 快照时间 {}（Unix 秒）\n文件　{}",
                if preview.fresh { "新建" } else { "合并" },
                preview.nickname,
                preview.exported_at,
                file.path.display()
            );
            println!(
                "包内 {} 条 · 新增 {} · 更新 {} · 删除 {} · 未变 {} · 跳过 {}",
                preview.incoming,
                preview.added,
                preview.updated,
                preview.deleted,
                preview.unchanged,
                preview.skipped
            );
            if preview.fresh {
                println!("新设备上的旧包可能缺少后续更正和删除决定，请优先使用最新的包。");
                println!("档案编号只在本机有效。切换前请用 /profile 核对昵称。");
            } else {
                println!("同一档案的删除标记优先，保留本机档案设置和用量账本。");
            }
            println!(
                "只导入自己可信的明文包。包内标识不能验证来源。确认后停止记录并清空当前上文，输入 /import confirm 继续。"
            );
            Ok(Pending {
                selected,
                action: Action::Import(Box::new(preview)),
                file,
                bytes,
            })
        }
    }

    pub(super) async fn transfer(
        &mut self,
        command: &str,
        line: &str,
        pending: &mut Option<Pending>,
    ) -> AppResult<()> {
        let previous = pending.take();
        let (_, args) = head(line);
        if args.is_empty() {
            println!("{HELP}");
        } else if syntax(args) == "confirm" {
            match previous {
                Some(p)
                    if p.selected == self.selected_student()
                        && matches!(
                            (command, &p.action),
                            ("/export", Action::Export(_)) | ("/import", Action::Import(_))
                        ) =>
                {
                    self.confirm_file(p).await?;
                }
                _ => println!("没有匹配的预览。请先指定文件，再紧接着确认。"),
            }
        } else {
            match self.preview_file(command, args).await {
                Ok(next) => {
                    std::io::stdout().flush()?;
                    *pending = Some(next);
                }
                Err(e) => println!("未生成预览。{e}"),
            }
        }
        Ok(())
    }

    async fn confirm_file(&mut self, pending: Pending) -> AppResult<()> {
        let Pending {
            selected,
            action,
            file,
            bytes,
        } = pending;
        match action {
            Action::Export(exported_at) => {
                let Some(id) = selected else {
                    return Ok(());
                };
                match self
                    .db
                    .export_archive_at(id, self.opt.offline(), exported_at)
                    .await
                {
                    Ok(now) if now == bytes => (),
                    Ok(_) => {
                        println!("{CHANGED}");
                        return Ok(());
                    }
                    Err(e) => {
                        println!("没有导出。{e}");
                        return Ok(());
                    }
                }
                match disk(move || file.write(&bytes)).await {
                    Ok(()) => println!("已导出本机明文知识包，请妥善保管。"),
                    Err(e) => println!("{e}"),
                }
            }
            Action::Import(preview) => {
                if let Err(e) = disk(move || {
                    if file.read()? != bytes {
                        return Err(CHANGED);
                    }
                    Ok(())
                })
                .await
                {
                    println!("没有导入。{e}");
                    return Ok(());
                }
                // Apply precisely the validated preview, not a reparsed copy.
                // Revoke the previous grant and discard old branch histories.
                self.stop().await?;
                match self.db.apply_import(*preview).await {
                    Ok(applied) => {
                        println!(
                            "已导入 · 新增 {} · 更新 {} · 删除 {}。未恢复记录权限或会话上文。",
                            applied.added, applied.updated, applied.deleted
                        );
                        let profile = self
                            .db
                            .get_profile(applied.student)
                            .await?
                            .ok_or(StoreError::NotFound)?;
                        self.switch(profile).await?;
                    }
                    Err(e) => println!("没有导入。{e} 请重新选择档案。"),
                }
            }
        }
        Ok(())
    }
}
