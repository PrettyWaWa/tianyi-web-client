fn main() {
    // rust-embed 编译期要求 folder 存在。首次 clone 尚未构建前端时创建空目录，
    // 此时二进制仍可启动，访问首页会提示先执行 npm run build。
    let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let dist = std::path::Path::new(&manifest).join("../frontend/dist");
    if !dist.exists() {
        let _ = std::fs::create_dir_all(&dist);
    }
    println!("cargo:rerun-if-changed=../frontend/dist");
}
