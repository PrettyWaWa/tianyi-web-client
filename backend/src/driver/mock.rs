use super::{CapacityInfo, CapacityScope, DriverResult, FileDriver, FileEntry};
use async_trait::async_trait;
use std::collections::HashSet;

/// Mock 总容量：2 TiB（仅示例，用于界面预览）
const MOCK_TOTAL: i64 = 2 * 1024 * 1024 * 1024 * 1024;

/// 递归汇总示例树中所有文件的体积
fn used_bytes(parent: i64, seen: &mut HashSet<i64>) -> i64 {
    if !seen.insert(parent) {
        return 0;
    }
    tree(parent)
        .iter()
        .map(|e| {
            if e.is_dir {
                used_bytes(e.id, seen)
            } else {
                e.size
            }
        })
        .sum()
}

/// Mock 驱动：内置示例文件树，供 UI 开发与预览；未登录时默认使用。
pub struct MockDriver;

fn dir(id: i64, parent: i64, name: &str, modified: &str) -> FileEntry {
    FileEntry {
        id,
        parent_id: parent,
        name: name.into(),
        is_dir: true,
        size: 0,
        modified: modified.into(),
        ext: "".into(),
    }
}

fn file(id: i64, parent: i64, name: &str, size: i64, modified: &str) -> FileEntry {
    let ext = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_lowercase())
        .unwrap_or_default();
    FileEntry {
        id,
        parent_id: parent,
        name: name.into(),
        is_dir: false,
        size,
        modified: modified.into(),
        ext,
    }
}

fn tree(parent: i64) -> Vec<FileEntry> {
    match parent {
        -11 => vec![
            dir(101, -11, "照片", "2026-12-18 09:20"),
            dir(102, -11, "视频", "2026-12-15 21:04"),
            dir(103, -11, "文档", "2026-12-10 14:33"),
            dir(104, -11, "音乐", "2026-11-30 18:00"),
            file(
                201,
                -11,
                "项目需求说明书 v3.1.pdf",
                2_483_712,
                "2026-12-19 16:40",
            ),
            file(
                202,
                -11,
                "架构评审会议纪要.docx",
                148_920,
                "2026-12-17 11:05",
            ),
            file(203, -11, "天翼云盘对接方案.md", 45_213, "2026-12-21 09:12"),
            file(
                204,
                -11,
                "demo_4k_short.mp4",
                8_241_254_400,
                "2026-12-08 22:31",
            ),
        ],
        101 => vec![
            file(
                211,
                101,
                "IMG_20261218_001.jpg",
                4_203_264,
                "2026-12-18 09:21",
            ),
            file(
                212,
                101,
                "IMG_20261218_002.jpg",
                3_881_984,
                "2026-12-18 09:21",
            ),
            file(
                213,
                101,
                "壁纸_wallpaper.png",
                12_884_901,
                "2026-12-05 20:00",
            ),
        ],
        102 => vec![
            file(
                221,
                102,
                "ECMusic_v3.1_演示.mp4",
                512_408_576,
                "2026-12-15 21:10",
            ),
            file(
                222,
                102,
                "EasyFile_透明UI_预览.mov",
                214_748_364,
                "2026-12-12 10:00",
            ),
        ],
        103 => vec![
            file(
                231,
                103,
                "EasyFile_多端适配规范.pdf",
                892_014,
                "2026-12-10 14:35",
            ),
            file(232, 103, "8SP_排期表.xlsx", 66_048, "2026-12-01 09:00"),
        ],
        104 => vec![
            file(
                241,
                104,
                "flac_demo_24bit.flac",
                38_000_000,
                "2026-11-30 18:02",
            ),
            file(242, 104, "podcast_ep12.mp3", 24_117_248, "2026-11-28 08:30"),
        ],
        _ => vec![],
    }
}

#[async_trait]
impl FileDriver for MockDriver {
    async fn list(&self, parent_id: i64) -> DriverResult<Vec<FileEntry>> {
        Ok(tree(parent_id))
    }

    async fn download_url(&self, file_id: i64) -> DriverResult<String> {
        Ok(format!(
            "https://mock.download.local/file/{file_id}（示例直链，登录后由天翼返回真实 CDN 地址）"
        ))
    }

    async fn capacity(&self) -> DriverResult<CapacityInfo> {
        let used = used_bytes(-11, &mut HashSet::new());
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
            updated_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            personal: Some(scope),
            family: None,
        })
    }
}
