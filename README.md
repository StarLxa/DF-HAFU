# 哈夫克账本 HAFU · 2.0.0 Beta 2.2

使用 Rust、Axum 和 SQLite 构建的三角洲行动战绩账本，支持按账号同步战绩、统计收益、设置目标和分享主页。默认只监听 127.0.0.1。请勿直接将本地版转发到公网。

[游戏账号预览](docs/ui-20261216/layout-web1360.png) · [平台设置预览](docs/ui-20261216/layout-admin.png) · [手机端游戏账号](docs/ui-20261216/layout-web390.png) · [手机端平台设置](docs/ui-20261216/layout-admin390.png)

## 快速体验

安装支持 Rust 2024 edition 的工具链后，在仓库根目录运行以下命令。macOS 用户也可双击「启动 HAFU.command」。

```bash
cargo run --locked
```

- [官网](http://127.0.0.1:3210/) · [虚构示例](http://127.0.0.1:3210/u/demo) · [注册](http://127.0.0.1:3210/register)
- [登录](http://127.0.0.1:3210/login) · [找回密码](http://127.0.0.1:3210/forgot) · [个人后台](http://127.0.0.1:3210/dashboard) · [平台管理](http://127.0.0.1:3210/admin)

全新库首个注册用户获得 UID 10001 和平台管理权限。演示用户不参与注册。没有预设密码，用户名注册后不可修改。可在主页设置中添加最多两个别名。主页默认私密。登录和访问凭证只保存在 HttpOnly、SameSite=Strict Cookie 中，分别有效 30 天和 24 小时。同一浏览器不同端口共享 Cookie，独立测试应使用单独的浏览器上下文。

本地启动后保持终端打开，按 Ctrl+C 停止服务。

使用 HAFU_PORT 改端口，HAFU_DIR 指定独立数据目录，HAFU_OFFLINE=1 禁止游戏请求。不要用共享目录作 HAFU_DIR。使用 HAFU_OWNER=已有用户名 启动程序可在本机授予该账号管理员权限，操作完成后程序退出。

## 建议验收顺序

1. 打开示例，切换今日和昨日收益、打开目标明细、翻页、缩放窗口。示例有 96 场模拟对局。两日收益都可见时，只有今日无有效对局且昨日有有效对局才默认展示昨日，否则默认展示今日。按北京时间结算，零净收益仍算有数据。手动切换只在本次页面内生效。
2. 创建账号，保存两道密保答案。没有绑定 QQ 时仅能通过密保重置密码。注册后可跳过绑定，独立测试其余功能。
3. 在游戏账号页扫码并核对角色。首次确认后永久绑定，重新扫码须同时匹配 QQ 和角色。账号关闭授权后保留绑定。需要另一 QQ 时请新注册账号。可在战绩范围中选择可查询的最早时间，实际历史深度依赖上游。
4. 在对局管理中设置地图和每元兑换的哈夫币数量，单局可手动覆盖。未知地图和 3931 强制不计入。今日及昨日汇总所有非模拟、已识别对局，目标只汇总指定范围和计入规则内的对局。
5. 目标管理支持净收益、总资产和余额。同一时间只有一个未归档目标，无目标时可配置第三张卡。起始时间与截止时间按北京时间精确至分钟，净收益按对局时间筛选，资产目标使用范围内最后一次成功采样。超额和亏损按原值保留。归档后不再重算。取消也会保存快照。新周期请自行选择开始时间，避免与上一个周期重叠。
6. 设置最多两个别名，用户名和别名共享名称池。增设空闲别名不受冷却影响，修改或移除已有别名需间隔 30 天。使用隐私窗口测试私密、密码或公开主页，检查数据隐藏及访客操作权限。允许显示原始战绩时访客仍可自行加总，隐藏汇总值不会隐藏原始行。
7. 账号安全支持修改密码及密保、会话撤销、注销和 7 天冷静期。平台管理员须先移交权限。注销后立即停止授权，到期后由运行中的清理任务删除主库记录并释放名称及 QQ。已有备份需另行处理。
8. 平台管理员可管理用户、暂停注册、保留名称、维护地图、修改公告与授权检查间隔、查看同步和操作日志、生成本地备份。

## 地图索引

服务将腾讯的完整地图索引缓存为 `HAFU_DIR/map-index.json`，默认路径为 `data/map-index.json`。每天北京时间 01:00 更新，启动时若缺失、损坏或错过更新则补拉。响应通过结构校验后才原子替换，失败后每 15 分钟重试。`HAFU_OFFLINE=1` 时不联网。原始索引保留重复记录和图片地址，独立于平台地图规则，不修改账本入账设置。

干员索引使用相同更新计划，缓存为 `HAFU_DIR/agent-index.json`。前台按每局 `armedForceId` 对应索引中的 `id`，显示 `avatar2` 和干员名。击败玩家使用 `killPlayer`，时长使用 `gameTime`。展示时间优先使用 `startTime`，结算、筛选及同步游标继续使用 `dtEventTime`。

## 数据与备份

数据库为 data/hafu-v2.sqlite3。认证密码与密保答案各自使用 Argon2id 加盐哈希。游戏授权为可直接使用的敏感凭据，存放在本机受限目录的 SQLite 中，未做独立密钥加密。请不要上传 data、备份或运行日志。备份通过 SQLite VACUUM INTO 在同一目录中生成，不会通过浏览器下载。

恢复时先停止程序，保留旧目录，使用一个新目录。以下示例使用 SQLite 备份接口生成独立恢复副本，替换命令中的备份文件名。建议恢复时清空登录会话及找回票据，避免旧授权重新生效。

```bash
umask 077
mkdir restored
sqlite3 -readonly data/backup-示例.sqlite3 ".backup restored/hafu-v2.sqlite3"
sqlite3 restored/hafu-v2.sqlite3 'PRAGMA integrity_check; DELETE FROM sessions; DELETE FROM tickets;'
HAFU_DIR="$PWD/restored" HAFU_OFFLINE=1 cargo run --locked
```

## 自动化验证

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
python3 tests/smoke.py
npm install --prefix "$TMPDIR/hafu-browser" playwright-core
NODE_PATH="$TMPDIR/hafu-browser/node_modules" node tests/browser.cjs
```

测试脚本自建临时数据库和端口。浏览器测试使用 macOS Google Chrome，可用 CHROME 环境变量覆盖可执行路径。图片保存到 /tmp/hafu-b2-*.png。运行 python3 tests/qr.py 会主动向腾讯申请一次二维码并测试等待和取消，不会扫码或使用真实账号。其余自动化测试无需腾讯连接。

## 本地版边界

- 默认只允许本地 HTTP 同源请求。生产部署示例位于 `deploy/`。设置 `HAFU_HTTPS=1` 后仅信任 `https://df.dn7.cn` 并启用 Secure Cookie。部署到其他域名时，请同步调整 `src/main.rs` 的来源校验和 `deploy/Caddyfile` 中的站点与重定向规则，重新构建程序，并在开放访问前初始化管理员。
- 公开访问、密码访问、分享链接在本机范围内生效。应持续完善找回防滥用、审核敏感凭据存储及第三方授权。图形验证码仅供本地流程验证。
- 腾讯的完整扫码确认、真实战绩导入、真实安全验证、已绑定 QQ 找回与跨两小时续期需由账号本人做现场验收。持续免扫码时长需要长期观察。
- 全天按访问触发战绩同步，间隔超过 30 分钟时自动更新，也可手动同步。出现授权失效或验证要求时暂停自动任务。资产缓存超过 5 分钟后，由有权同步的访问触发异步更新。单次拉取最多 50 页，未完成不提交。上游无到期时间时显示未提供。

## 平台管理

平台导航独立于个人后台。通过 /admin/users 按 UID、用户名、别名和状态查找用户，/admin/sync 查看已绑定用户的同步情况。列表在浏览器中每页显示 10 人。用户详情支持强制下线、主页设为私密、禁用与恢复账号。强制下线撤销平台登录会话及临时票据，保留游戏授权。设为私密同时撤销访客凭证，用户之后可以重新开放主页。管理员、演示账号和注销中的账号不能通过这些操作修改。管理操作写入审计日志。

## WeGame 授权与同步

首次绑定或重新授权后立即同步。之后打开账本或个人后台时，距离上次成功同步超过 30 分钟才自动拉取。平台另行检查授权，默认每 60 分钟一次。

日常同步按账号查找数据库中最新一局的房间 ID，遇到该局就停止翻页。首次同步或将账本起始时间提前时，会继续读取历史对局，直到起始时间或列表末尾。补录成功后恢复增量同步。

[查看会话维护、分页、验证流程和历史分析报告](docs/wegame/README.md)

## 模块与维护

| 负责内容 | 文件 |
| --- | --- |
| HTTP 入口、静态文件白名单 | `src/main.rs`、`src/web.rs` |
| 平台用户视图与管理操作 | `src/users/platform.rs` |
| 账号绑定、权限校验、共享锁 | `src/game.rs` |
| 访问时判断、导入和缓存 | `src/game/battles.rs` |
| 定期授权检查和重试 | `src/game/renewal.rs` |
| WeGame 授权检查、换票和网页会话 | `src/wegame/maintenance.rs`、`src/wegame/web_session.rs` |
| 页面入口、可复用控件、时间与数字格式 | `web/app.js`、`web/ui.js` |
| 公开账本的目标进度、7 / 14 / 30 天收益图和战局展开视图 | `web/board.js`、`web/board.css` |
| 账本指标、对局表格和分页 | `web/ledger.js` |
| 访问触发、同步按钮反馈、验证接续 | `web/sync.js` |
| 平台设置、个人游戏账号、两页共用样式 | `web/platform.js`、`web/game.js`、`web/tasks.css` |

前端使用浏览器原生 ES 模块，由 Rust 编译时嵌入。新增模块需在 `src/web.rs` 声明路由。修改前端后重新构建，浏览器测试读取编译出的服务。运行 `cargo test --locked`、`cargo build --locked`、`python3 tests/smoke.py` 和 `node tests/browser.cjs`。浏览器测试需要 playwright-core 和 Chrome，可用 CHROME 指定浏览器路径，测试在临时离线库中运行。
