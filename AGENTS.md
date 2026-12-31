# DF 本地操作硬性规则

- 当前项目的唯一工作目录为 DF 仓库根目录。先确认物理路径，无论当前会话从哪里打开，均不得在其他目录创建、修改或删除项目文件。禁止使用系统临时目录、用户主目录、共享缓存和外部构建目录，禁止通过符号链接把写入引到仓库之外。
- 所有本地工具命令，包括生成文件、安装依赖、测试、构建及清理，均由仓库根目录的 `./df` 启动。多条命令及文件重定向放在 `./df /bin/bash -c` 内。脚本强制启用 macOS 写入沙盒。如果沙盒无法启动则停止，禁止绕过、放行外部目录或改用系统临时目录。
- Rust 和 Cargo 只允许 1.100.1。不得切换到 stable、nightly 或其他版本，不改系统默认工具链。发现版本冲突只修复项目内的 1.100.1。
- 临时文件放 `.local/tmp/`，缓存放 `.local/cache/`，构建放 `target/`，截图放 `.local/screenshots/`。测试结束回收本轮临时数据库和进程。禁止把项目依赖、日志和凭据提交到 Git。
- `data/` 和 `.local/archive/` 可能包含真实数据与历史凭据，勿执行旧部署脚本。
- 常用验证命令为 `./df cargo test --locked --offline`、`./df cargo build --locked --offline`、`./df python3 tests/smoke.py` 和 `./df node tests/browser.cjs`。
