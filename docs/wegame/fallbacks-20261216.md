# HAFU 战绩和授权备用方案

2026 年 12 月 16 日调研，供后续 Rust 实现评审。本文没有启用任何备用数据源。

## 先区分故障发生在哪里

| 现象 | 可以尝试 | 仍然需要解决 |
| --- | --- | --- |
| HAFU 服务端会话失效，用户本机官网能查看战绩 | 账本主人从已登录的官方战绩页主动同步选中的数据 | 电脑需在线，首次使用要确认角色 |
| WeGame 数据服务整体不可用，QQ 小程序仍可显示 | 以小程序为独立核对来源，预览截图识别结果或受支持的导出数据 | 没有可验证的对局 ID 时只暂存 |
| 上游要求安全验证 | 沿用原有验证和恢复逻辑 | 暂停重试，保留上次成功数据和时间 |
| 两个渠道都无可用授权 | 账本主人按官方流程重新授权，成功后增量补齐 | 不覆盖正常缓存，不把过期显示为零收益 |

12 月 16 日的诊断表明，网页检查会在缺少 `uin` 时返回新业务票。HAFU 已增加对既有角色的核对，实际持续时长还要靠后续线上样本确认。平板登录、游戏授权和战绩数据可用性要分别评估。

## 方案一　平板 QQ 二次认证

[官方 QQ 应用](https://apps.apple.com/cn/app/qq/id444934666?platform=ipad)支持 iPad。[腾讯云 QQ 登录文档](https://cloud.tencent.com/document/product/1441/62653)说明应用使用各自的 App ID 和回调地址。未找到腾讯公开提供的接口，允许 HAFU 通过平板 QQ 登录在服务器上持续获得 WeGame 或小程序战绩访问权限。

[Mirai](https://github.com/mamoe/mirai/blob/dev/docs/Bots.md)列过多种平板协议，[icqq 分支](https://github.com/acruxgao/icqq)的扫码说明同时提到 Watch 限制和 iPad，未提供当下在 WeGame 上持续二次授权的验证记录。[go-cqhttp](https://github.com/Mrs4s/go-cqhttp)已停止维护。不能根据能生成登录二维码推定能完成二次认证。HAFU 不应为查询游戏数据托管用户完整的 QQ 客户端会话。

如需验证，先在官方平板客户端上由用户确认目标应用、角色和授权范围。随后分别观察 QQ 客户端、独立浏览器中的 WeGame 页面和 HAFU 的授权状态。只有在获得受支持的目标应用授权渠道且能独立续期时，再评估集成。

## 方案二　三角洲官网 QQ 授权

12 月 15 日留存的两轮真实账号诊断结果如下。未在本次调研中重新调用这些登录接口。

| 官网数据编号 | 之前的实测 | 对 HAFU 的意义 |
| --- | --- | --- |
| `317814` | 能取到 `totalprice` 和 `noncurrentasset`，两项之和与游戏里约 1.04B 的总资产相符 | 可先做资产交叉核对。单次近似吻合不足以确认稳定口径，也不能推算哈夫币余额 |
| `316969` | 返回 `solDetail`、近期收益和藏品等摘要 | 这次响应里没有逐局列表 |
| `319386` | 每轮的余额及战绩请求均返回 `ret=100`，提示服务不可用 | 保留旧值，等待有可用的新样本再判断 |

[DeltaForceAPI 的说明](https://github.com/l1n6yun/DeltaForceAPI)也记录了第三项异常。其 [Game.php](https://github.com/l1n6yun/DeltaForceAPI/blob/master/src/Game.php#L210-L255) 中名为 assets 的方法获取装备等资料，不能只凭接口名判断能取到哈夫币余额。

[历史战绩样例](https://delta-force.apifox.cn/324491296e0)有两列金额和时间、地图、干员等信息，样例日期为 2025 年 7 月，未展示稳定房间 ID。该样例中的 AMS 流水号不能作为单局主键。[Yunzai 插件](https://github.com/Entropy-Increase-Team/delta-force-plugin/blob/1a00e85a8a32078b2fd1124a4776d131fb62eefb/components/Code.js#L530-L532)与 [Koishi 插件](https://github.com/Entropy-Increase-Team/koishi-plugin-delta-force/blob/0783e7995466e7362ee9ec4315d883695023c631/src/api.ts#L237-L250)均请求第三方的 `/df/person/record`，未证实其当前后端独立于 WeGame。不能将用户登录凭据转交这些服务做测试。

## 建议先验证的备选　账本主人在浏览器里主动同步

参考 [SJZpro 的浏览器内查询](https://github.com/ehmh/SJZpro)和 [Delta Force Data Center 的本地存储与导出](https://github.com/BerryWoo/delta-force-data-center)。这条路线可以应对服务端授权掉线，仍依赖本机 WeGame 页面能正常展示数据。

1. 用户从个人后台发起一次同步，在已登录的官方战绩页选取本人的记录。先考虑本地预览或官方允许的导出。只传必要的结构化字段，排除 Cookie、网页存储、队友资料和完整网页响应。
2. HAFU 校验当前账本主人、一次性提交凭据和绑定角色。访客无导入权限。客户端上传的数据可被修改，标明来源，与服务端校验过的记录冲突时暂存待核对。
3. 先做只读比对。对齐同一批已知对局的房间 ID、结算时间、地图、收益和净收益。独立来源的角色 ID 可能属于不同命名空间，不能直接按昵称绑定。
4. 每个账号按稳定的房间 ID 去重。原有分页边界仅由已确认的权威记录推进，防止临时导入的最新一局挡住历史补录。缺失字段不写零，未核验记录不计目标、不触发自动停页。

| 字段 | 当前 WeGame | 官网历史样例 | 核对要求 |
| --- | --- | --- | --- |
| 对局 ID | `roomId` | 未展示 | 必须证明可跨渠道去重 |
| 收益 | `gainedPrice` | `FinalPrice` | 实测同一局金额，区分缺失和零 |
| 净收益 | `ProfitLoss` | `flowCalGainedPrice` | 覆盖正、负、零值，同局比较 |
| 地图、干员 | `mapId`、`armedForceId` | `MapId`、`ArmedForceId` | 沿用地图规则，3931 等特殊模式不计入 |
| 撤离、时长 | `gameResult`、`gameTime` | `EscapeFailReason`、`DurationS` | 各自核对枚举与时间单位 |

建议试验覆盖至少 20 局，包含失败、负收益、重复翻页及特殊模式。模拟中断后恢复，要求无重复入账、无遗漏、主来源恢复后可核对。全程不使用货币流水、昨日收益接口或资产差额代算逐局净收益。
