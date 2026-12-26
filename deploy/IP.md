# 使用公网 IPv4 部署 HAFU

适用于独立的 Linux 服务器。将示例 IP `192.0.2.1` 换成固定公网 IPv4。开放 TCP 80、443，保持 HAFU 仅监听回环地址。以下配置使用 Caddy 和独立环境中的 Certbot 5.4 或更高版本，证书名统一为 `hafu-ip`。参见 [Let's Encrypt 的 IP 证书说明](https://letsencrypt.org/2026/03/11/shorter-certs-certbot)。

## iframe 嵌入

当前 IP 站点的 Caddy 配置通过 `-X-Frame-Options` 移除上游的嵌入限制，允许任意来源嵌入全站，包括登录和管理页面。此配置存在点击劫持风险。登录会话仍使用 `SameSite=Strict`，跨站 iframe 可能需要在独立窗口登录和操作后台。如要恢复禁止嵌入，将该行改回 `X-Frame-Options DENY` 并重载 Caddy。

## 初次部署

1. 安装 Caddy、Python venv 和系统信任库。在 `/opt/hafu-certbot` 建立 venv 并安装 Certbot。创建 `/var/www/hafu-acme`，让 Caddy 用户可读取。首次申请前用以下临时 Caddyfile 提供 HTTP 验证，重载 Caddy。

   ```caddyfile
   http://192.0.2.1 {
       root * /var/www/hafu-acme
       file_server
   }
   ```

2. 用下列命令申请，首次运行按提示完成 ACME 注册。可以先加 `--dry-run` 测试。

   ```sh
   /opt/hafu-certbot/bin/certbot certonly --preferred-profile shortlived \
     --webroot --webroot-path /var/www/hafu-acme \
     --ip-address 192.0.2.1 --cert-name hafu-ip
   ```

3. 为 `hafu.service`、`caddy.service` 各安装一个同样的 systemd 覆盖文件，位置为 `/etc/systemd/system/<服务名>.service.d/hafu-ip.conf`。两处 IP 必须相同。

   ```ini
   [Service]
   Environment=HAFU_HTTPS_HOST=192.0.2.1
   ```

4. 安装本目录的 `hafu-cert-install` 至 `/usr/local/sbin/`，所有者 root，权限 0755。安装 `hafu.service`、`hafu-cert.service`、`hafu-cert.timer` 至 `/etc/systemd/system/`，运行 `systemctl daemon-reload`，执行一次 `/usr/local/sbin/hafu-cert-install`。证书和私钥副本只允许 root 和 caddy 组读取。将 `Caddyfile.ip` 安装为 `/etc/caddy/Caddyfile`，重启 Caddy 使环境变量生效。
5. 创建系统用户和组 hafu，将程序安装到 `/opt/hafu/hafu-beta`。在开放访问前，准备已初始化管理员的 SQLite 数据库。若从旧机迁移，先停旧服务，使用 SQLite 备份接口建立快照并校验完整性，保留旧机回滚副本。通过加密通道传输数据库、两个索引文件及日志，核对校验和。将 `/var/lib/hafu` 及内容设为 hafu 用户和组所有，目录权限 0700，数据文件 0600。避免两台主机同时维护同一账号。
6. 运行 `systemctl enable --now caddy hafu hafu-cert.timer`。核对新站证书、同源 API、账本数据和授权维护状态，确认后禁用旧机应用的开机自启。新 IP 需要重新登录账本，WeGame 授权由数据库保存。

## 续签检查

保留 80 端口及验证目录。定时器每天检查四次。Certbot 续签后，安装脚本同步证书并强制重载 Caddy。Caddy 的 systemd 单元需使用带 `--force` 的 reload 命令，确保配置内容不变时也重新加载证书。

```sh
systemctl start hafu-cert.service
systemctl list-timers hafu-cert.timer
/opt/hafu-certbot/bin/certbot renew --cert-name hafu-ip --dry-run
curl -I https://192.0.2.1/
```

证书检查失败时查看 `journalctl -u hafu-cert.service`。切换 IP 时重新申请对应的证书，并更新两个服务的环境变量。数据库、日志、证书私钥和部署凭据应始终留在 Git 之外。
