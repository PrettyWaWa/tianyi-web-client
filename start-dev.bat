@echo off
chcp 65001 >nul
cd /d %~dp0

echo [1/2] 启动 Rust 后端 (http://localhost:8090) ...
start "tianyi-backend" cmd /k "cd backend && cargo run"

echo [2/2] 启动前端 (http://localhost:5173) ...
start "tianyi-frontend" cmd /k "cd frontend && npm install && npm run dev"

echo.
echo 两个窗口已启动，等待依赖安装和编译完成后访问：
echo   网页客户端  http://localhost:5173
echo   后端 API    http://localhost:8090
echo.
echo 首次运行说明见 启动说明.txt
pause
