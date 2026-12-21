//! 驱动层单元测试：纯函数、强类型响应解析、分页累积器、登录状态机前置校验（不触网）
use super::api::{
    check_op_resp, combine_capacity, normalize_create_date, pick_family_id, ListAccumulator,
};
use super::types::*;
use super::util::*;
use super::Cloud189Driver;
use crate::driver::{upload_slice_count, upload_slice_size, AuthProvider, DriverError};
use crate::session::SessionStore;
use serde_json::json;
use std::sync::{Arc, RwLock};

fn test_driver() -> Cloud189Driver {
    let dir = std::env::temp_dir().join(format!("tianyi-ut-{}", uuid::Uuid::new_v4()));
    let session = dir.join("session.json");
    let device = dir.join("device.json");
    let store = Arc::new(RwLock::new(SessionStore::new(session.to_str().unwrap())));
    Cloud189Driver::with_device_path(store, device.to_str().unwrap())
}

// ---------- 签名与 URL 工具 ----------

#[test]
fn hmac_matches_rfc2202_vector() {
    // RFC 2202 test case 2
    assert_eq!(
        hmac_sha1_hex_upper("Jefe", "what do ya want for nothing?"),
        "EFFCDF6AE5EB2FA2D27416D5F184DF9C259A7C79"
    );
    assert_eq!(
        hmac_sha1_hex_upper("key", "The quick brown fox jumps over the lazy dog"),
        "DE7C9B85B8B78AA6BC8A7A36F70A90701C9DB4D9"
    );
}

#[test]
fn url_path_of_extracts_path_only() {
    assert_eq!(
        url_path_of("https://api.cloud.189.cn/listFiles.action?pageNum=1#top"),
        "/listFiles.action"
    );
    assert_eq!(url_path_of("http://example.com/a/b/c?x=1"), "/a/b/c");
    assert_eq!(url_path_of("https://example.com"), "/");
    assert_eq!(url_path_of("https://example.com?x=1"), "/");
}

#[test]
fn sign_get_uses_fixed_format_and_path() {
    let sig = sign_get(
        "sk-001",
        "secret-key",
        "https://api.cloud.189.cn/listFiles.action?pageNum=1",
        "Mon, 21 Dec 2026 00:00:00 GMT",
    );
    // 对应签名串：SessionKey=sk-001&Operate=GET&RequestURI=/listFiles.action&Date=Mon, 21 Dec 2026 00:00:00 GMT
    assert_eq!(sig, "36D7631B9C26CCD1A45AB0D82192940C1D149C1B");
}

#[test]
fn extract_param_finds_quoted_assignments() {
    let body = r#"var lt = "abc123"; var reqId = "r-1"; var encryptUrl = "https://e/x";"#;
    assert_eq!(extract_param(body, "lt").as_deref(), Some("abc123"));
    assert_eq!(extract_param(body, "reqId").as_deref(), Some("r-1"));
    assert_eq!(
        extract_param(body, "encryptUrl").as_deref(),
        Some("https://e/x")
    );
    assert_eq!(extract_param(body, "missing"), None);
    assert_eq!(extract_param("lt = \"unterminated", "lt"), None);
}

#[test]
fn normalize_download_url_handles_entities_and_scheme() {
    assert_eq!(
        normalize_download_url("http://cdn.example.com/a?x=1&amp;y=2"),
        "https://cdn.example.com/a?x=1&y=2"
    );
    assert_eq!(
        normalize_download_url("https://cdn.example.com/a?x=1&amp;y=2"),
        "https://cdn.example.com/a?x=1&y=2"
    );
    assert_eq!(
        normalize_download_url("https://cdn.example.com/plain"),
        "https://cdn.example.com/plain"
    );
}

#[test]
fn extension_of_handles_missing_and_uppercase_ext() {
    assert_eq!(extension_of("photo.JPG"), "jpg");
    assert_eq!(extension_of("archive.tar.gz"), "gz");
    assert_eq!(extension_of("README"), "");
    assert_eq!(extension_of("项目需求说明书 v3.1.pdf"), "pdf");
    assert_eq!(extension_of(".gitignore"), "gitignore");
}

#[test]
fn parse_headers_skips_invalid_entries() {
    let map = parse_headers(vec![
        ("X-Good".into(), "ok".into()),
        ("Bad\nName".into(), "x".into()),
        ("X-Bad-Value".into(), "line\r\nbreak".into()),
    ]);
    assert_eq!(map.get("x-good").and_then(|v| v.to_str().ok()), Some("ok"));
    assert_eq!(map.len(), 1);
}

#[test]
fn client_suffix_contains_expected_fields() {
    let s = client_suffix();
    let names: Vec<&str> = s.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(names, vec!["clientType", "version", "channelId", "rand"]);
    assert_eq!(s[0].1, "TELEPC");
    assert_eq!(s[2].1, "web_cloud.189.cn");
    assert!(s[3].1.contains('_'));
}

// ---------- 强类型响应解析 ----------

#[test]
fn list_response_tolerates_string_number_and_missing_ids() {
    let raw = json!({
        "fileListAO": {
            "folderList": [
                {"id": "101", "name": "照片", "lastOpTime": "2026-12-18 09:20"},
                {"id": 102, "name": "视频", "lastOpTime": 20261215},
                {"name": "无 id 目录"}
            ],
            "fileList": [
                {"id": 201, "name": "a.PDF", "size": "2048", "lastOpTime": "2026-12-19 10:00"},
                {"id": "202", "name": "README"}
            ]
        }
    });
    let resp: ListFilesResp = serde_json::from_value(raw).unwrap();
    let ao = resp.file_list_ao;
    assert_eq!(ao.folder_list.len(), 3);
    assert_eq!(ao.folder_list[0].id, Some(101));
    assert_eq!(ao.folder_list[1].last_op_time, "20261215");
    assert_eq!(ao.folder_list[2].id, None);

    assert_eq!(ao.file_list[0].id, Some(201));
    assert_eq!(ao.file_list[0].size, 2048);
    assert_eq!(ao.file_list[1].id, Some(202));
    assert_eq!(ao.file_list[1].size, 0);
    assert_eq!(ao.file_list[1].last_op_time, "");
}

#[test]
fn list_response_defaults_when_fields_missing_or_null() {
    let empty: ListFilesResp = serde_json::from_str("{}").unwrap();
    assert!(empty.file_list_ao.folder_list.is_empty());
    assert!(empty.file_list_ao.file_list.is_empty());

    let null_ao: ListFilesResp = serde_json::from_str(r#"{"fileListAO":null}"#).unwrap();
    assert!(null_ao.file_list_ao.folder_list.is_empty());

    let null_lists: ListFilesResp =
        serde_json::from_str(r#"{"fileListAO":{"folderList":null,"fileList":null}}"#).unwrap();
    assert!(null_lists.file_list_ao.folder_list.is_empty());
    assert!(null_lists.file_list_ao.file_list.is_empty());
}

#[test]
fn qr_state_missing_status_is_unknown_not_success() {
    let missing: QrStateResp = serde_json::from_str("{}").unwrap();
    assert_eq!(missing.status, -999);

    let ok: QrStateResp = serde_json::from_str(
        r#"{"status":"0","msg":"success","redirectUrl":"https://cloud.189.cn/redirect"}"#,
    )
    .unwrap();
    assert_eq!(ok.status, 0);
    assert_eq!(ok.redirect_url, "https://cloud.189.cn/redirect");
}

#[test]
fn session_response_defaults_res_code_to_failure() {
    let missing: SessionResp = serde_json::from_str("{}").unwrap();
    assert_eq!(missing.res_code, -1);

    let ok: SessionResp = serde_json::from_str(
        r#"{"res_code":"0","loginName":"tester","sessionKey":"k","sessionSecret":"s","accessToken":12345}"#,
    )
    .unwrap();
    assert_eq!(ok.res_code, 0);
    assert_eq!(ok.login_name, "tester");
    assert_eq!(ok.session_key, "k");
    assert_eq!(ok.session_secret, "s");
    assert_eq!(ok.access_token, "12345");
}

#[test]
fn login_submit_and_sms_response_defaults() {
    let failed: LoginSubmitResp =
        serde_json::from_str(r#"{"result":-1,"msg":"账号或密码错误"}"#).unwrap();
    assert_eq!(failed.result, -1);
    assert!(failed.to_url.is_empty());
    assert_eq!(failed.msg, "账号或密码错误");

    let sms: SmsSendResp = serde_json::from_str(r#"{"result":"0"}"#).unwrap();
    assert_eq!(sms.result, 0);
    assert!(sms.msg.is_empty());
}

// ---------- 分页累积器 ----------

fn folder(id: Option<i64>, name: &str, modified: &str) -> FolderItem {
    FolderItem {
        id,
        name: name.into(),
        last_op_time: modified.into(),
    }
}

fn file(id: Option<i64>, name: &str, size: i64, modified: &str) -> FileItem {
    FileItem {
        id,
        name: name.into(),
        size,
        last_op_time: modified.into(),
    }
}

#[test]
fn accumulator_dedups_repeated_folders_and_stops() {
    let mut acc = ListAccumulator::new("-11");
    let repeated_folders = || {
        vec![
            folder(Some(1), "照片", "2026-12-18 09:00"),
            folder(Some(2), "视频", "2026-12-17 09:00"),
        ]
    };

    let page1 = FileListAo {
        folder_list: repeated_folders(),
        file_list: vec![file(Some(101), "a.jpg", 10, "2026-12-19 09:00")],
    };
    let page2 = FileListAo {
        folder_list: repeated_folders(),
        file_list: vec![file(Some(102), "b.pdf", 20, "2026-12-20 09:00")],
    };
    let page3 = FileListAo {
        folder_list: repeated_folders(),
        file_list: vec![file(Some(102), "b.pdf", 20, "2026-12-20 09:00")],
    };

    assert!(acc.apply(&page1, 2)); // raw 3 >= 2，新增 3
    assert!(acc.apply(&page2, 2)); // raw 3 >= 2，新增 1
    assert!(!acc.apply(&page3, 2)); // 全部重复，新增 0 → 停止

    let out = acc.finish();
    assert_eq!(out.len(), 4, "重复回传的目录不应导致条目重复");
    assert_eq!(
        out.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        vec!["照片", "视频", "b.pdf", "a.jpg"],
        "目录在前，各自按修改时间倒序"
    );
    assert!(out[0].is_dir && out[1].is_dir);
    assert_eq!(out[0].parent_id, "-11");
    assert_eq!(out[0].id, "1");
    assert_eq!(out[2].ext, "pdf");
    assert_eq!(out[3].ext, "jpg");
    assert_eq!(out[2].size, 20);
}

#[test]
fn accumulator_stops_on_empty_or_partial_page() {
    let mut empty_acc = ListAccumulator::new("-11");
    assert!(!empty_acc.apply(&FileListAo::default(), 1000));
    assert!(empty_acc.finish().is_empty());

    let mut acc = ListAccumulator::new("-11");
    let partial = FileListAo {
        folder_list: vec![],
        file_list: vec![file(Some(1), "x.txt", 1, "2026-01-01")],
    };
    assert!(!acc.apply(&partial, 1000));
    assert_eq!(acc.finish().len(), 1);
}

#[test]
fn accumulator_ignores_items_without_id() {
    let mut acc = ListAccumulator::new("5");
    let page = FileListAo {
        folder_list: vec![folder(None, "坏目录", "")],
        file_list: vec![file(Some(7), "ok.txt", 5, "2026-01-01")],
    };
    assert!(!acc.apply(&page, 10));
    let out = acc.finish();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].id, "7");
    assert_eq!(out[0].parent_id, "5");
}

#[test]
fn accumulator_continues_only_when_page_is_full_and_has_new_items() {
    let mut acc = ListAccumulator::new("-11");
    let full = FileListAo {
        folder_list: vec![],
        file_list: vec![
            file(Some(1), "a", 1, ""),
            file(Some(2), "b", 1, ""),
            file(Some(3), "c", 1, ""),
        ],
    };
    assert!(acc.apply(&full, 3));
    // 同样 3 条且全部重复 → 不再翻页
    assert!(!acc.apply(&full, 3));
    assert_eq!(acc.finish().len(), 3);
}

// ---------- 家庭云解析 ----------

#[test]
fn family_list_response_tolerates_numeric_and_string_ids() {
    // 真实响应形状：familyId 为数字，remarkName 含账号；文件 ID 为 18 位数字
    let resp: FamilyListResp = serde_json::from_value(json!({
        "familyInfoResp": [
            {"count": 1, "createTime": "2018-02-01 03:19:34", "familyId": 597403759,
             "remarkName": "17736533503的家", "type": 2, "useFlag": 1, "userRole": 1}
        ]
    }))
    .unwrap();
    assert_eq!(resp.family_info_resp.len(), 1);
    assert_eq!(resp.family_info_resp[0].family_id, "597403759");
    assert_eq!(resp.family_info_resp[0].remark_name, "17736533503的家");

    let list: FamilyListFilesResp = serde_json::from_value(json!({
        "fileListAO": {
            "count": 3,
            "fileList": [
                {"id": 923861196645725783u64, "name": "DocSearch.rar", "size": 113380356i64,
                 "lastOpTime": "2025-05-30 20:59:35"},
                {"id": "424751196600626828", "name": "Driver.zip", "size": "1667919915",
                 "lastOpTime": "2025-05-30 15:22:40"}
            ],
            "folderList": [
                {"id": 923821198100228632u64, "name": "Electron + Vue 3 桌面应用开发",
                 "lastOpTime": "2025-06-09 20:16:30"},
                {"id": null, "name": "缺 ID 目录", "lastOpTime": ""}
            ]
        }
    }))
    .unwrap();
    let ao = list.file_list_ao;
    assert_eq!(ao.file_list.len(), 2);
    assert_eq!(ao.file_list[0].id, "923861196645725783");
    assert_eq!(ao.file_list[1].id, "424751196600626828");
    assert_eq!(ao.file_list[1].size, 1_667_919_915);

    let mut acc = ListAccumulator::new("");
    // 4 条原始条目（含 1 条缺 ID），未满页 → 停止；跨页重复也能去重
    assert!(!acc.apply_family(&ao, 10));
    let out = acc.finish();
    assert_eq!(out.len(), 3, "缺 ID 的目录应被忽略");
    assert_eq!(out[0].id, "923821198100228632");
    assert!(out[0].is_dir);
    assert_eq!(out[0].parent_id, "");
    assert_eq!(out[1].name, "DocSearch.rar");
    assert_eq!(out[1].parent_id, "");
    assert_eq!(out[2].name, "Driver.zip");
    assert_eq!(out[2].ext, "zip");
    assert_eq!(out[2].parent_id, "");
}

#[test]
fn pick_family_id_prefers_matching_remark_and_falls_back_to_first() {
    let info = |id: &str, remark: &str| FamilyInfoItem {
        family_id: id.into(),
        remark_name: remark.into(),
    };
    let list = vec![
        info("", "无效家庭"),
        info("111", "张三的家"),
        info("222", "13800000000的家"),
    ];
    // 备注包含登录名 → 命中第二个
    assert_eq!(pick_family_id(&list, "13800000000").as_deref(), Some("222"));
    // 都匹配不上 → 取第一个有效家庭
    assert_eq!(pick_family_id(&list, "99999").as_deref(), Some("111"));
    // 没有有效家庭 → None（映射为「未开通家庭云」）
    assert_eq!(pick_family_id(&[info("", "空")], "13800000000"), None);
    assert_eq!(pick_family_id(&[], "13800000000"), None);
}

// ---------- 容量合并 ----------

#[test]
fn capacity_combines_personal_and_family_scopes() {
    // 真实响应形状：个人云约 4T + 家庭云 4T，顶层 totalSize 为两者之和（约 8T）
    let resp: CapacityInfoResp = serde_json::from_value(json!({
        "account": "177****3503@189.cn",
        "res_code": 0,
        "res_message": "成功",
        "totalSize": 8_812_554_616_832i64,
        "cloudCapacityInfo": {
            "freeSize": 3_914_918_236_287i64,
            "mail189UsedSize": 0,
            "totalSize": 4_414_508_105_728i64,
            "usedSize": 499_589_869_441i64
        },
        "familyCapacityInfo": {
            "freeSize": 2_080_920_771_634i64,
            "totalSize": 4_398_046_511_104i64,
            "usedSize": 2_317_125_739_470i64
        }
    }))
    .unwrap();
    let info = combine_capacity(&resp, "2026-12-21 15:40:00".into());
    assert_eq!(info.total, 8_812_554_616_832);
    assert_eq!(info.used, 2_816_715_608_911);
    assert_eq!(info.free, 5_995_839_007_921);
    assert_eq!(info.used + info.free, info.total);
    // 顶层 totalSize = 个人云 + 家庭云 → 存储融合账户
    assert!(info.merged);
    let p = info.personal.unwrap();
    assert_eq!(p.total, 4_414_508_105_728);
    assert_eq!(p.used, 499_589_869_441);
    let f = info.family.unwrap();
    assert_eq!(f.total, 4_398_046_511_104);
    assert_eq!(f.used, 2_317_125_739_470);
}

#[test]
fn capacity_without_family_scope_uses_personal_only() {
    // 未开通家庭云：familyCapacityInfo 为 null/缺失时不参与合计，freeSize 缺失按 total-used 补齐
    let resp: CapacityInfoResp = serde_json::from_value(json!({
        "res_code": 0,
        "res_message": "成功",
        "cloudCapacityInfo": { "totalSize": "1073741824", "usedSize": 268435456 },
        "familyCapacityInfo": null
    }))
    .unwrap();
    let info = combine_capacity(&resp, "2026-12-21 15:40:00".into());
    assert_eq!(info.total, 1_073_741_824);
    assert_eq!(info.used, 268_435_456);
    assert_eq!(info.free, 805_306_368);
    assert!(info.personal.is_some());
    assert!(info.family.is_none());
    // 只有一个容量域时不存在「分开」问题，按融合池展示
    assert!(info.merged);
}

#[test]
fn capacity_non_fused_account_keeps_scopes_separate() {
    // 未融合账户：顶层 totalSize 只等于个人云自身容量（4T），家庭云空间独立（1G）
    let resp: CapacityInfoResp = serde_json::from_value(json!({
        "res_code": 0,
        "res_message": "成功",
        "totalSize": 4_414_508_105_728i64,
        "cloudCapacityInfo": {
            "totalSize": 4_414_508_105_728i64,
            "usedSize": 499_589_869_441i64,
            "freeSize": 3_914_918_236_287i64
        },
        "familyCapacityInfo": {
            "totalSize": 1_073_741_824i64,
            "usedSize": 10i64,
            "freeSize": 1_073_741_814i64
        }
    }))
    .unwrap();
    let info = combine_capacity(&resp, "2026-12-21 15:40:00".into());
    assert!(!info.merged);
    assert_eq!(info.personal.as_ref().unwrap().total, 4_414_508_105_728);
    assert_eq!(info.family.as_ref().unwrap().total, 1_073_741_824);
    // 合计值仍为两域之和，供需要时展示
    assert_eq!(info.total, 4_414_508_105_728i64 + 1_073_741_824i64);
}

// ---------- 登录状态机前置校验（不触网）----------

#[tokio::test]
async fn auth_status_without_session_is_logged_out() {
    let d = test_driver();
    let st = d.auth_status().await;
    assert!(!st.logged_in);
    assert_eq!(st.driver, "cloud189");
}

#[tokio::test]
async fn password_login_rejects_blank_credentials_without_network() {
    let d = test_driver();
    let err = d.password_login("  ", "x").await.unwrap_err();
    assert!(matches!(err, DriverError::InvalidInput(_)));
    let err = d.password_login("user", "").await.unwrap_err();
    assert!(matches!(err, DriverError::InvalidInput(_)));
}

#[tokio::test]
async fn unknown_login_id_returns_flow_missing() {
    let d = test_driver();
    let err = d.qr_poll("nope").await.unwrap_err();
    assert!(matches!(err, DriverError::LoginFlowMissing(_)));
    let err = d.submit_captcha("nope", "1234").await.unwrap_err();
    assert!(matches!(err, DriverError::LoginFlowMissing(_)));
    let err = d.sms_submit("nope", "123456").await.unwrap_err();
    assert!(matches!(err, DriverError::LoginFlowMissing(_)));
}

#[tokio::test]
async fn captcha_and_sms_validate_empty_inputs() {
    let d = test_driver();
    assert!(matches!(
        d.submit_captcha("", "1234").await.unwrap_err(),
        DriverError::InvalidInput(_)
    ));
    assert!(matches!(
        d.submit_captcha("id", "  ").await.unwrap_err(),
        DriverError::InvalidInput(_)
    ));
    assert!(matches!(
        d.sms_submit(" ", "123456").await.unwrap_err(),
        DriverError::InvalidInput(_)
    ));
    assert!(matches!(
        d.sms_submit("id", "").await.unwrap_err(),
        DriverError::InvalidInput(_)
    ));
}

// ---------- 文件操作响应 ----------

#[test]
fn sign_post_uses_post_operate_and_differs_from_get() {
    let url = "https://api.cloud.189.cn/renameFile.action";
    let date = "Mon, 21 Dec 2026 12:00:00 GMT";
    assert_eq!(
        sign_post("key", "secret", url, date),
        sign_request("key", "secret", "POST", url, date)
    );
    assert_ne!(
        sign_post("key", "secret", url, date),
        sign_get("key", "secret", url, date)
    );
}

#[test]
fn check_op_resp_treats_empty_and_zero_as_success() {
    assert!(check_op_resp("", "", "新建").is_ok());
    assert!(check_op_resp("0", "成功", "新建").is_ok());
    let e = check_op_resp("FileAlreadyExists", "", "重命名").unwrap_err();
    assert!(matches!(e, DriverError::InvalidInput(m) if m.contains("同名")));
    let e = check_op_resp("InvalidName", "名称非法", "重命名").unwrap_err();
    assert!(matches!(e, DriverError::Upstream(m) if m.contains("名称非法")));
}

#[test]
fn folder_op_resp_parses_personal_and_family_shapes() {
    // 个人云带 res_code=0 与数字 ID / 负 parentId
    let p: FolderOpResp = serde_json::from_value(json!({
        "res_code": 0, "res_message": "成功", "id": 324911292412680476u64,
        "name": "新建文件夹", "parentId": -11, "lastOpTime": "2026-12-21 20:31:42"
    }))
    .unwrap();
    assert_eq!(p.res_code, "0");
    assert_eq!(p.id, "324911292412680476");
    assert_eq!(p.parent_id, "-11");
    assert_eq!(p.name, "新建文件夹");
    // 家庭云不带 res_code，parentId 为 18 位数字
    let f: FolderOpResp = serde_json::from_value(json!({
        "id": 623501292353398931u64, "name": "家庭测试",
        "parentId": 41541113791745536u64, "lastOpTime": "2026-12-21 20:31:50"
    }))
    .unwrap();
    assert_eq!(f.res_code, "");
    assert_eq!(f.id, "623501292353398931");
    assert_eq!(f.parent_id, "41541113791745536");
    // 批量任务响应：res_code 可能是字符串错误码
    let b: BatchTaskResp = serde_json::from_value(json!({
        "res_code": "FileAlreadyExists", "res_message": "存在同名文件", "taskId": "20261221203143142"
    }))
    .unwrap();
    assert_eq!(b.res_code, "FileAlreadyExists");
    assert_eq!(b.task_id, "20261221203143142");
    let st: BatchTaskStateResp =
        serde_json::from_value(json!({"failedCount": 0, "taskStatus": 4})).unwrap();
    assert_eq!(st.task_status, 4);
    assert_eq!(st.failed_count, 0);
}

// ---------- 上传会话（M2）----------

#[test]
fn upload_slice_size_and_count_match_189_rule() {
    const MIB: i64 = 1024 * 1024;
    const TEN: i64 = 10 * MIB;
    // 小文件同样取 10 MiB 分片（不能等于文件大小）
    assert_eq!(upload_slice_size(1), TEN);
    assert_eq!(upload_slice_size(TEN), TEN);
    assert_eq!(upload_slice_size(TEN + 1), TEN);
    // 超过 999 个 10 MiB 分片后改用 20 MiB
    assert_eq!(upload_slice_size(TEN * 999), TEN);
    assert_eq!(upload_slice_size(TEN * 999 + 1), 20 * MIB);
    assert_eq!(upload_slice_size(TEN * 2 * 999), 20 * MIB);
    // 超过 1998 个 10 MiB 分片后按分片数上限放大，至少 50 MiB
    assert_eq!(upload_slice_size(40 * 1024 * MIB), 50 * MIB);

    assert_eq!(upload_slice_count(1, TEN), 1);
    assert_eq!(upload_slice_count(TEN, TEN), 1);
    assert_eq!(upload_slice_count(TEN + 1, TEN), 2);
    assert_eq!(upload_slice_count(25 * MIB, TEN), 3);
    assert_eq!(upload_slice_count(0, TEN), 0);
}

#[test]
fn aes_ecb_pkcs7_hex_matches_openssl_vector() {
    // 期望值由 `openssl enc -aes-128-ecb -K <key hex> -nosalt` 生成
    let got = aes_ecb_pkcs7_hex("fileMd5=ABC&fileName=a.txt", "0123456789abcdef").unwrap();
    assert_eq!(
        got,
        "F7E6A07DFA58A3BBA753CDC7FBB2AF2D101515F29C9CC6781D6D032315570E75"
    );
    // 密钥取前 16 字节，密钥过短时报内部错误
    assert!(aes_ecb_pkcs7_hex("a=1", "short").is_err());
}

#[test]
fn sign_with_params_appends_encrypted_params() {
    let url = "https://upload.cloud.189.cn/person/initMultiUpload";
    let date = "Mon, 21 Dec 2026 12:00:00 GMT";
    let enc = "ABCDEF";
    let got = sign_request_with_params("key", "secret", "GET", url, date, enc);
    let expected = hmac_sha1_hex_upper(
        "secret",
        &format!("SessionKey=key&Operate=GET&RequestURI=/person/initMultiUpload&Date={date}&params={enc}"),
    );
    assert_eq!(got, expected);
    // 无加密参数时与普通 GET 签名一致
    assert_eq!(
        sign_request_with_params("key", "secret", "GET", url, date, ""),
        sign_get("key", "secret", url, date)
    );
}

#[test]
fn upload_responses_parse_success_and_commit_file() {
    let init: UploadInitResp = serde_json::from_value(json!({
        "code": "SUCCESS",
        "data": {
            "uploadType": 1,
            "uploadHost": "https://upload.cloud.189.cn",
            "uploadFileId": "2801_1_0cbbc330-d0ce-42bd-ac48-15eb990d3ff6",
            "fileDataExists": 0
        }
    }))
    .unwrap();
    assert_eq!(init.code, "SUCCESS");
    assert_eq!(
        init.data.upload_file_id,
        "2801_1_0cbbc330-d0ce-42bd-ac48-15eb990d3ff6"
    );
    assert_eq!(init.data.file_data_exists, 0);

    // fileDataExists 可能是数字 1 或字符串 "1"
    let rapid: UploadInitResp = serde_json::from_value(json!({
        "code": "SUCCESS", "data": {"uploadFileId": "x", "fileDataExists": "1"}
    }))
    .unwrap();
    assert_eq!(rapid.data.file_data_exists, 1);

    let commit: UploadCommitResp = serde_json::from_value(json!({
        "code": "SUCCESS",
        "file": {
            "userFileId": 924341292429023354u64,
            "fileName": "ty-up-probe.txt",
            "fileSize": 3900,
            "fileMd5": "FE89F5ACA7BA70935B54A7E78C6BE8B8",
            "createDate": "Dec 21, 2026, 8:57:32 PM",
            "rev": 20261221205732u64,
            "userId": 448399262
        }
    }))
    .unwrap();
    assert_eq!(commit.code, "SUCCESS");
    assert_eq!(commit.file.user_file_id, "924341292429023354");
    assert_eq!(commit.file.file_size, 3900);
    assert_eq!(commit.file.file_name, "ty-up-probe.txt");

    // 错误响应允许没有 data/file
    let err: UploadCommitResp =
        serde_json::from_value(json!({"code": "InvalidSignature", "msg": "signature check false"}))
            .unwrap();
    assert_eq!(err.code, "InvalidSignature");
    assert!(err.file.user_file_id.is_empty());
}

#[test]
fn normalize_create_date_converts_to_list_format() {
    assert_eq!(
        normalize_create_date("Dec 21, 2026, 8:57:32 PM"),
        "2026-12-21 20:57:32"
    );
    assert_eq!(
        normalize_create_date("Dec 21, 2026, 9:05:00 AM"),
        "2026-12-21 09:05:00"
    );
    // 已是目标格式或无法解析时原样保留
    assert_eq!(
        normalize_create_date("2026-12-21 20:57:32"),
        "2026-12-21 20:57:32"
    );
    assert_eq!(normalize_create_date(""), "");
}

#[test]
fn parse_part_headers_keeps_raw_values_and_equals_signs() {
    let raw = "Content-Type=application/octet-stream&Authorization=AWS SZshenghuo:gH2IK1Q2pWyCjAf/vrqPsZlNKPo=&Content-MD5=7FtymuWjXC3hrrVg+KbT2g==&Date=Mon, 21 Dec 2026 12:57:30 GMT&x-amz-limit=rate=12800";
    let h = parse_part_headers(raw);
    // Base64 里的 + / = 不能被 URL 解码破坏
    assert_eq!(h["Content-MD5"], "7FtymuWjXC3hrrVg+KbT2g==");
    assert_eq!(h["Date"], "Mon, 21 Dec 2026 12:57:30 GMT");
    assert_eq!(
        h["Authorization"],
        "AWS SZshenghuo:gH2IK1Q2pWyCjAf/vrqPsZlNKPo="
    );
    // 值里自带等号时只按首个 = 切分
    assert_eq!(h["x-amz-limit"], "rate=12800");
    assert_eq!(h.len(), 5);
    assert!(parse_part_headers("").is_empty());
}

#[test]
fn upload_urls_resp_parses_part_numbers_and_headers() {
    let resp: UploadUrlsResp = serde_json::from_value(json!({
        "code": "SUCCESS",
        "uploadUrls": {
            "partNumber_2": {"requestURL": "https://oss.example/2", "requestHeader": "Content-Type=application/octet-stream&Date=Mon, 21 Dec 2026 12:57:30 GMT"},
            "partNumber_1": {"requestURL": "https://oss.example/1", "requestHeader": "Content-Type=application/octet-stream"}
        }
    }))
    .unwrap();
    assert_eq!(resp.code, "SUCCESS");
    assert_eq!(resp.upload_urls.len(), 2);
    assert_eq!(
        resp.upload_urls["partNumber_1"].request_url,
        "https://oss.example/1"
    );
    assert!(resp.upload_urls["partNumber_2"]
        .request_header
        .contains("Date="));
}
