use super::{
    CapacityInfo, CapacityScope, DriverError, DriverResult, FileDriver, FileEntry, FileOpItem,
    FileScope, TransferAction, UploadCommitRequest, UploadInit, UploadInitRequest, UploadPartSpec,
    UploadPartUrl,
};
use async_trait::async_trait;
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Mutex;

/// Mock 总容量：2 TiB（仅示例，用于界面预览）
const MOCK_TOTAL: i64 = 2 * 1024 * 1024 * 1024 * 1024;

/// Mock 驱动：内置示例文件树，可增删改移，供 UI 开发与测试；仅显式配置 driver=mock 时使用。
pub struct MockDriver {
    personal: Mutex<Vec<FileEntry>>,
    family: Mutex<Vec<FileEntry>>,
    next_id: AtomicI64,
}

impl Default for MockDriver {
    fn default() -> Self {
        Self::new()
    }
}

fn dir(id: &str, parent: &str, name: &str, modified: &str) -> FileEntry {
    FileEntry {
        id: id.into(),
        parent_id: parent.into(),
        name: name.into(),
        is_dir: true,
        size: 0,
        modified: modified.into(),
        ext: "".into(),
    }
}

fn file(id: &str, parent: &str, name: &str, size: i64, modified: &str) -> FileEntry {
    let ext = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_lowercase())
        .unwrap_or_default();
    FileEntry {
        id: id.into(),
        parent_id: parent.into(),
        name: name.into(),
        is_dir: false,
        size,
        modified: modified.into(),
        ext,
    }
}

/// 个人云示例树（根 `-11`）
fn tree(parent: &str) -> Vec<FileEntry> {
    match parent {
        "-11" => vec![
            dir("101", "-11", "照片", "2026-12-18 09:20"),
            dir("102", "-11", "视频", "2026-12-15 21:04"),
            dir("103", "-11", "文档", "2026-12-10 14:33"),
            dir("104", "-11", "音乐", "2026-11-30 18:00"),
            file(
                "201",
                "-11",
                "项目需求说明书 v3.1.pdf",
                2_483_712,
                "2026-12-19 16:40",
            ),
            file(
                "202",
                "-11",
                "架构评审会议纪要.docx",
                148_920,
                "2026-12-17 11:05",
            ),
            file(
                "203",
                "-11",
                "天翼云盘对接方案.md",
                45_213,
                "2026-12-21 09:12",
            ),
            file(
                "204",
                "-11",
                "demo_4k_short.mp4",
                8_241_254_400,
                "2026-12-08 22:31",
            ),
        ],
        "101" => vec![
            file(
                "211",
                "101",
                "IMG_20261218_001.jpg",
                4_203_264,
                "2026-12-18 09:21",
            ),
            file(
                "212",
                "101",
                "IMG_20261218_002.jpg",
                3_881_984,
                "2026-12-18 09:21",
            ),
            file(
                "213",
                "101",
                "壁纸_wallpaper.png",
                12_884_901,
                "2026-12-05 20:00",
            ),
        ],
        "102" => vec![
            file(
                "221",
                "102",
                "ECMusic_v3.1_演示.mp4",
                512_408_576,
                "2026-12-15 21:10",
            ),
            file(
                "222",
                "102",
                "EasyFile_透明UI_预览.mov",
                214_748_364,
                "2026-12-12 10:00",
            ),
        ],
        "103" => vec![
            file(
                "231",
                "103",
                "EasyFile_多端适配规范.pdf",
                892_014,
                "2026-12-10 14:35",
            ),
            file("232", "103", "8SP_排期表.xlsx", 66_048, "2026-12-01 09:00"),
        ],
        "104" => vec![
            file(
                "241",
                "104",
                "flac_demo_24bit.flac",
                38_000_000,
                "2026-11-30 18:02",
            ),
            file(
                "242",
                "104",
                "podcast_ep12.mp3",
                24_117_248,
                "2026-11-28 08:30",
            ),
        ],
        _ => vec![],
    }
}

/// 家庭云示例树（根为空串，ID 为数字字符串，模拟真实上游 18 位 ID 的字符串形态）
fn family_tree(parent: &str) -> Vec<FileEntry> {
    match parent {
        "" => vec![
            dir("923821198100228632", "", "家庭相册", "2026-12-18 20:16"),
            dir("124561173190303318", "", "家庭共享资料", "2026-12-10 19:35"),
            file(
                "923861196645725783",
                "",
                "春节全家福.jpg",
                9_437_184,
                "2026-12-19 21:02",
            ),
            file(
                "424751196600626828",
                "",
                "家庭账单_2026.xlsx",
                163_840,
                "2026-12-16 10:22",
            ),
        ],
        "923821198100228632" => vec![
            file(
                "923861196645725784",
                "923821198100228632",
                "年夜饭_01.jpg",
                5_112_320,
                "2026-12-19 21:10",
            ),
            file(
                "923861196645725785",
                "923821198100228632",
                "全家福_合影.jpg",
                6_881_280,
                "2026-12-19 21:12",
            ),
        ],
        "124561173190303318" => vec![file(
            "923861196645725786",
            "124561173190303318",
            "家庭影音_备份.zip",
            1_667_919_915,
            "2026-12-10 19:35",
        )],
        _ => vec![],
    }
}

fn collect_tree(tree_fn: fn(&str) -> Vec<FileEntry>, parent: &str, out: &mut Vec<FileEntry>) {
    for e in tree_fn(parent) {
        if e.is_dir {
            collect_tree(tree_fn, &e.id, out);
        }
        out.push(e);
    }
}

fn root_of(scope: FileScope) -> &'static str {
    match scope {
        FileScope::Personal => "-11",
        FileScope::Family => "",
    }
}

impl MockDriver {
    pub fn new() -> Self {
        let mut personal = Vec::new();
        collect_tree(tree, "-11", &mut personal);
        let mut family = Vec::new();
        collect_tree(family_tree, "", &mut family);
        Self {
            personal: Mutex::new(personal),
            family: Mutex::new(family),
            next_id: AtomicI64::new(900_000),
        }
    }

    fn space(&self, scope: FileScope) -> &Mutex<Vec<FileEntry>> {
        match scope {
            FileScope::Personal => &self.personal,
            FileScope::Family => &self.family,
        }
    }

    fn new_id(&self) -> String {
        // 与真实上游一致：ID 为数字字符串（个人云接口校验 ID 为整数）
        self.next_id.fetch_add(1, Ordering::SeqCst).to_string()
    }

    fn now() -> String {
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
    }

    fn validate_name(name: &str) -> DriverResult<String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(DriverError::InvalidInput("名称不能为空".into()));
        }
        if name == "." || name == ".." || name.contains(['/', '\\']) {
            return Err(DriverError::InvalidInput(
                "名称不能包含 / 或 \\，也不能是 . 或 ..".into(),
            ));
        }
        Ok(name.to_string())
    }

    fn sibling_exists(list: &[FileEntry], parent: &str, name: &str, skip_id: Option<&str>) -> bool {
        list.iter()
            .any(|e| e.parent_id == parent && e.name == name && Some(e.id.as_str()) != skip_id)
    }

    /// 汇总某批条目及其所有后代 ID
    fn collect_ids(list: &[FileEntry], seeds: &[String]) -> HashSet<String> {
        let mut ids: HashSet<String> = seeds.iter().cloned().collect();
        loop {
            let before = ids.len();
            for e in list {
                if ids.contains(&e.parent_id) {
                    ids.insert(e.id.clone());
                }
            }
            if ids.len() == before {
                break;
            }
        }
        ids
    }

    /// 复制子树（新 ID 挂到 parent_id 下）
    fn clone_subtree(&self, list: &mut Vec<FileEntry>, src_id: &str, parent_id: &str) {
        let Some(src) = list.iter().find(|e| e.id == src_id).cloned() else {
            return;
        };
        let children: Vec<String> = if src.is_dir {
            list.iter()
                .filter(|e| e.parent_id == src_id)
                .map(|e| e.id.clone())
                .collect()
        } else {
            vec![]
        };
        let new_id = self.new_id();
        let mut copy = src;
        copy.id = new_id.clone();
        copy.parent_id = parent_id.to_string();
        list.push(copy);
        for child in children {
            self.clone_subtree(list, &child, &new_id);
        }
    }

    /// 目标目录是否是 source_id 自身或其子孙（防止把目录移动到自身内部）
    fn is_inside(list: &[FileEntry], source_id: &str, target_id: &str) -> bool {
        let mut cur = target_id.to_string();
        for _ in 0..512 {
            if cur == source_id {
                return true;
            }
            match list.iter().find(|e| e.id == cur) {
                Some(e) => cur = e.parent_id.clone(),
                None => return false,
            }
        }
        true
    }
}

#[async_trait]
impl FileDriver for MockDriver {
    async fn list(&self, scope: FileScope, parent_id: &str) -> DriverResult<Vec<FileEntry>> {
        let list = self.space(scope).lock().unwrap();
        let mut out: Vec<FileEntry> = list
            .iter()
            .filter(|e| e.parent_id == parent_id)
            .cloned()
            .collect();
        out.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| b.modified.cmp(&a.modified))
        });
        Ok(out)
    }

    async fn download_url(&self, scope: FileScope, file_id: &str) -> DriverResult<String> {
        let space = match scope {
            FileScope::Personal => "personal",
            FileScope::Family => "family",
        };
        Ok(format!(
            "https://mock.download.local/{space}/file/{file_id}（示例直链，登录后由天翼返回真实 CDN 地址）"
        ))
    }

    async fn mkdir(
        &self,
        scope: FileScope,
        parent_id: &str,
        name: &str,
    ) -> DriverResult<FileEntry> {
        let name = Self::validate_name(name)?;
        let mut list = self.space(scope).lock().unwrap();
        if parent_id != root_of(scope) && !list.iter().any(|e| e.id == parent_id && e.is_dir) {
            return Err(DriverError::InvalidInput("目标目录不存在".into()));
        }
        if Self::sibling_exists(&list, parent_id, &name, None) {
            return Err(DriverError::InvalidInput(
                "同名文件已存在，请更换名称".into(),
            ));
        }
        let entry = FileEntry {
            id: self.new_id(),
            parent_id: parent_id.to_string(),
            name,
            is_dir: true,
            size: 0,
            modified: Self::now(),
            ext: String::new(),
        };
        list.push(entry.clone());
        Ok(entry)
    }

    async fn rename(
        &self,
        scope: FileScope,
        id: &str,
        is_dir: bool,
        new_name: &str,
    ) -> DriverResult<FileEntry> {
        let new_name = Self::validate_name(new_name)?;
        let mut list = self.space(scope).lock().unwrap();
        let Some(idx) = list.iter().position(|e| e.id == id && e.is_dir == is_dir) else {
            return Err(DriverError::InvalidInput("文件或文件夹不存在".into()));
        };
        let parent_id = list[idx].parent_id.clone();
        if Self::sibling_exists(&list, &parent_id, &new_name, Some(id)) {
            return Err(DriverError::InvalidInput(
                "同名文件已存在，请更换名称".into(),
            ));
        }
        let entry = &mut list[idx];
        entry.name = new_name.clone();
        entry.modified = Self::now();
        if !entry.is_dir {
            entry.ext = new_name
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_lowercase())
                .unwrap_or_default();
        }
        Ok(entry.clone())
    }

    async fn delete(&self, scope: FileScope, items: &[FileOpItem]) -> DriverResult<()> {
        if items.is_empty() {
            return Ok(());
        }
        let seeds: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
        let mut list = self.space(scope).lock().unwrap();
        let ids = Self::collect_ids(&list, &seeds);
        list.retain(|e| !ids.contains(&e.id));
        Ok(())
    }

    async fn transfer(
        &self,
        scope: FileScope,
        action: TransferAction,
        items: &[FileOpItem],
        target_id: &str,
        _target_name: &str,
    ) -> DriverResult<()> {
        if items.is_empty() {
            return Ok(());
        }
        let root = root_of(scope);
        let mut list = self.space(scope).lock().unwrap();
        if target_id != root && !list.iter().any(|e| e.id == target_id && e.is_dir) {
            return Err(DriverError::InvalidInput("目标目录不存在".into()));
        }
        for item in items {
            if !list.iter().any(|e| e.id == item.id) {
                return Err(DriverError::InvalidInput(format!(
                    "条目不存在：{}",
                    item.name
                )));
            }
            if action == TransferAction::Move
                && item.is_dir
                && Self::is_inside(&list, &item.id, target_id)
            {
                return Err(DriverError::InvalidInput(
                    "不能将文件夹移动到自身或其子目录中".into(),
                ));
            }
            if Self::sibling_exists(&list, target_id, &item.name, None) {
                return Err(DriverError::InvalidInput(
                    "目标位置存在同名文件，请先重命名或删除".into(),
                ));
            }
        }
        match action {
            TransferAction::Move => {
                for item in items {
                    if let Some(e) = list.iter_mut().find(|e| e.id == item.id) {
                        e.parent_id = target_id.to_string();
                        e.modified = Self::now();
                    }
                }
            }
            TransferAction::Copy => {
                for item in items {
                    let src_id = item.id.clone();
                    self.clone_subtree(&mut list, &src_id, target_id);
                }
            }
        }
        Ok(())
    }

    async fn upload_init(&self, req: &UploadInitRequest) -> DriverResult<UploadInit> {
        let list = self.space(req.scope).lock().unwrap();
        if req.parent_id != root_of(req.scope)
            && !list.iter().any(|e| e.id == req.parent_id && e.is_dir)
        {
            return Err(DriverError::InvalidInput("目标目录不存在".into()));
        }
        // Mock 秒传语义：目标目录已有同名同大小文件时，视为云端已有相同数据，直接完成
        if let Some(existing) = list.iter().find(|e| {
            !e.is_dir
                && e.parent_id == req.parent_id
                && e.name == req.file_name
                && e.size == req.file_size
        }) {
            return Ok(UploadInit {
                upload_file_id: format!("mock-upload-{}", self.new_id()),
                file: Some(existing.clone()),
            });
        }
        Ok(UploadInit {
            upload_file_id: format!("mock-upload-{}", self.new_id()),
            file: None,
        })
    }

    async fn upload_part_urls(
        &self,
        scope: FileScope,
        upload_file_id: &str,
        parts: &[UploadPartSpec],
    ) -> DriverResult<Vec<UploadPartUrl>> {
        let host = match scope {
            FileScope::Personal => "personal",
            FileScope::Family => "family",
        };
        Ok(parts
            .iter()
            .map(|p| {
                let mut headers = BTreeMap::new();
                headers.insert(
                    "Content-Type".to_string(),
                    "application/octet-stream".to_string(),
                );
                UploadPartUrl {
                    part_number: p.part_number,
                    url: format!(
                        "https://mock-upload.local/{host}/{upload_file_id}/part/{}",
                        p.part_number
                    ),
                    headers,
                }
            })
            .collect())
    }

    async fn upload_part_put(
        &self,
        _scope: FileScope,
        _upload_file_id: &str,
        _part: &UploadPartSpec,
        data: bytes::Bytes,
    ) -> DriverResult<()> {
        if data.is_empty() {
            return Err(DriverError::InvalidInput("分片内容为空".into()));
        }
        // Mock 不保存分片数据；分片内容与提交在后续 commit 阶段统一结算
        Ok(())
    }

    async fn upload_commit(&self, req: &UploadCommitRequest) -> DriverResult<FileEntry> {
        let mut list = self.space(req.scope).lock().unwrap();
        if req.parent_id != root_of(req.scope)
            && !list.iter().any(|e| e.id == req.parent_id && e.is_dir)
        {
            return Err(DriverError::InvalidInput("目标目录不存在".into()));
        }
        // 同名条目（与上游一致）：不覆盖时自动改名为「原名(YYYYMMDDHHMMSS).ext」；
        // 覆盖时移除旧条目（含同名目录的子树）再由新文件占用原名。
        let mut name = req.file_name.clone();
        if let Some(old_id) = list
            .iter()
            .find(|e| e.parent_id == req.parent_id && e.name == name)
            .map(|e| e.id.clone())
        {
            if req.overwrite {
                let ids = Self::collect_ids(&list, std::slice::from_ref(&old_id));
                list.retain(|e| !ids.contains(&e.id));
            } else {
                let stamp: String = Self::now().chars().filter(|c| c.is_ascii_digit()).collect();
                let (stem, ext) = match name.rsplit_once('.') {
                    Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
                    _ => (name.clone(), String::new()),
                };
                let mut candidate = format!("{stem}({stamp}){ext}");
                let mut n = 2;
                while list
                    .iter()
                    .any(|e| e.parent_id == req.parent_id && e.name == candidate)
                {
                    candidate = format!("{stem}({stamp}-{n}){ext}");
                    n += 1;
                }
                name = candidate;
            }
        }
        let entry = FileEntry {
            id: self.new_id(),
            parent_id: req.parent_id.clone(),
            name: name.clone(),
            is_dir: false,
            size: req.file_size,
            modified: Self::now(),
            ext: name
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_lowercase())
                .unwrap_or_default(),
        };
        list.push(entry.clone());
        Ok(entry)
    }

    async fn capacity(&self) -> DriverResult<CapacityInfo> {
        let list = self.personal.lock().unwrap();
        let reachable = Self::collect_ids(&list, &["-11".to_string()]);
        let used: i64 = list
            .iter()
            .filter(|e| !e.is_dir && reachable.contains(&e.id))
            .map(|e| e.size)
            .sum();
        let scope = CapacityScope {
            total: MOCK_TOTAL,
            used,
            free: (MOCK_TOTAL - used).max(0),
        };
        Ok(CapacityInfo {
            total: scope.total,
            used: scope.used,
            free: scope.free,
            merged: true,
            updated_at: Self::now(),
            personal: Some(scope),
            family: None,
        })
    }
}
