# 无线连接传输加密与令牌存储（v3.6 安全加固）

状态：已实现（对应 3.5.0 发布审查 #1、#8）。英文版：[WIRELESS_SECURITY.en.md](WIRELESS_SECURITY.en.md)。

## 1. 范围

- 无线会话强制使用本加密层。USB 会话走 `adb reverse` 的 `127.0.0.1` 隧道：视频仍是原来的 `DXH1` 明文协议；触控只有在手机设置了触控密钥并完成挑战-应答后才加密（与无线同一套 ChaCha20），未设密钥的默认 USB 触控是明文 legacy 记录。
- 无线视频通道（TCP 27183）与无线触控通道（TCP 27184）都要求配对时保存的 32 字节访问令牌，令牌既用于鉴权也用于派生会话密钥。
- 无线发现（UDP 27185）、配对请求/应答与 `connect_req` 不在本加密层内；它们不携带令牌。
- 目标：链路上不再出现令牌原文、视频负载、触控坐标、上行统计与日志的明文。

## 2. 视频通道 v2 握手（无线）

记号：`cn` = 客户端 16 字节随机数，`sn` = 服务端 16 字节随机数，`token` = 配对的 32 字节访问令牌，
所有十六进制均为**小写**，每行以 `\n` 结尾，单行不超过 128 字节（含 LF）。

```
手机                                    电脑
 │  DXH2 <hz>\n                          │  首行：面板刷新率，格式同 DXH1（0..1000）
 │  DXA2 <cn 32hex>\n                    │  客户端随机数
 │                                       │  校验格式，生成 sn
 │                        DXC2 <sn 32hex>\n
 │  DXP2 <proof 64hex>\n                 │  proof = HMAC-SHA256(token, "DXv2 client proof" || cn || sn)
 │                                       │  常数时间比较；失败按 IP 计入限流并断开
 │                        （此后电脑→手机的所有字节均为密文）
 │                        <DXS3 视频握手头 + note>（密文）
 │                        <帧头+访问单元>…（密文）
 │  （此后手机→电脑的所有字节均为密文）
 │  <DXU1/DXL1/DXP1/DXK1 行>…（密文）
```

- 电脑端在 `DXP2` 校验通过后立即启用发送加密；手机端发出 `DXP2` 后立即启用双向加密。
  因此紧随其后的 `DXS3/DXS2` 握手头也是密文。手机端不再发送 `DXA1` 行，也不再在握手后重发 `DXH1` 行。
- 旧客户端（`DXH1` + `DXA1` 明文令牌）在无线端口被拒绝，日志提示对方版本过旧、需更新手机端；不会回显令牌或握手内容。
- 超时：三条客户端行合计 1.5 秒（沿用 `AUTH_TIMEOUT`）；任一行过长、格式错误或不匹配都关闭连接，失败计入原有的按 IP 限流（5 次 / 5 秒 → 停 10 秒）。

### 2.1 密钥派生

`derive_key(key, label, context) = HMAC-SHA256(key, label || context)`（`dx-core::crypto::derive_key`）。

| 用途 | 计算 |
| --- | --- |
| 手机→电脑方向密钥 | `HMAC-SHA256(token, "DXv2 c2s key" ‖ cn ‖ sn)` |
| 电脑→手机方向密钥 | `HMAC-SHA256(token, "DXv2 s2c key" ‖ cn ‖ sn)` |
| 手机→电脑方向 ChaCha20 nonce | `HMAC-SHA256(token, "DXv2 c2s nonce" ‖ cn ‖ sn)` 的前 12 字节 |
| 电脑→手机方向 ChaCha20 nonce | `HMAC-SHA256(token, "DXv2 s2c nonce" ‖ cn ‖ sn)` 的前 12 字节 |
| 客户端证明 `proof` | `HMAC-SHA256(token, "DXv2 client proof" ‖ cn ‖ sn)` |

### 2.2 加密算法

- ChaCha20（RFC 8439）流密码：32 字节密钥、96 位 nonce、初始块计数器 0。实现见 `rust/dx-core/src/crypto.rs`
  （RFC 8439 §2.3.2 与 §2.4.2 标准向量测试），安卓端 `ChaCha20.java` 与之逐字节一致。
- 每个方向各有独立的密钥与 nonce，计数器从 0 连续递增，跨越任意次读写保持块内偏移不变；密文与明文等长，不额外填充。
- 计数器为 32 位，每方向可加密最多 256 GiB 后回绕（40 Mbps 约 14 小时）；会话结束即丢弃密钥，重新连接使用新的随机数和新密钥。
- 没有前向保密（密钥派生自长期令牌）；如后续引入椭圆曲线密钥交换属另一阶段。

## 3. 无线触控通道

触控通道原有的挑战-应答鉴权（`dx-input/src/auth.rs`：4 字节随机 nonce → 16 字节 HMAC 证明）保留，
**证明通过之后**手机发往电脑的所有 9 字节触控记录改为 ChaCha20 密文；挑战与证明仍为明文记录（证明不泄露令牌）。

| 用途 | 计算 |
| --- | --- |
| key | `HMAC-SHA256(secret, "DXv2 touch c2s key" ‖ nonce_le)`，`secret` 为触控鉴权密钥（无线会话即同一访问令牌） |
| nonce | `HMAC-SHA256(secret, "DXv2 touch c2s nonce" ‖ nonce_le)` 的前 12 字节 |

- `nonce_le` 是该连接挑战记录里的 4 字节 little-endian 数。电脑从第 4 条证明记录验证通过后，把同一读循环里剩下的字节和后续所有字节按密文解密；手机在四条款证明写完后立即切换到加密写入。
- 电脑→手机方向仍然只有初始挑战一条明文记录；加密后双方不再发送其他控制记录。
- USB 会话的触控服务是 `AuthMode::Compat`：手机设了触控密钥并完成挑战-应答时同样加密（密钥来自该触控密钥）；未做认证的 legacy 客户端兼容放行，保持明文。

## 4. 令牌存储

### 4.1 电脑端 `D:\DroidExtend\data\wireless.json`

- 每个已配对设备的 `token` 字段由 DPAPI（`CryptProtectData`，当前 Windows 用户作用域，`CRYPTPROTECT_UI_FORBIDDEN`）保护，
  落盘为 `dpapi:v1:<hex>`（DPAPI 密文的十六进制）；内存与协议里仍是原始的 32 字节令牌。
- 读取兼容 `dpapi:v1:` 密文、旧的 64 位十六进制明文与旧字节数组。发现旧明文时整份文件立即改写成密文；改写失败只记录错误，旧文件保持原样，绝不写入新的明文。
- 任何一次保存都先把所有令牌加密，加密失败就不写文件（返回错误），不会退回明文。非 Windows 平台或 DPAPI 不可用时同样如此。
- 解密失败（换了 Windows 用户、文件被改动）时跳过该设备并记录错误原因（不写令牌），其他设备不受影响。
- 只用 Windows 标准库（`crypt32.dll`），不引入新依赖。

### 4.2 安卓端已配对电脑（`LanClient` SharedPreferences）

- 令牌用 Android Keystore 里的不可导出 AES-256-GCM 密钥（别名 `droidextend.pairing.v1`）加密后保存，
  存储值为 `enc:v1:<base64(iv ‖ ciphertext)>`（IV 12 字节随机，每次写入新 IV，GCM 标签 16 字节附在密文后）；`paired_at`、地址等非机密字段保持原文。
- 旧版本的 64 位十六进制明文令牌在首次读取时加密并回写；回写失败只记录日志、保留原有数据不动。
- 保存时任何一条令牌加密失败就整体放弃写入（不会把新的明文写进存储）。解密失败（密文损坏、换了设备或密钥失效）时跳过该条并记一条不含令牌的警告日志，其他条目照常读取。
- 未配对设备没有令牌；忘记设备时连同密文一起删除。

## 5. 测试与验收

- `cargo test -p dx-core crypto::`：ChaCha20 标准向量、流分块、密钥派生。
- `dx-session` 的 `tests/wireless_auth.rs` 覆盖 v2 握手：`v2_handshake_is_accepted_and_encrypts_the_header`、`v2_lines_split_across_packets_are_reassembled`、`v2_handshake_tolerates_crlf`、`without_token_legacy_hello_is_unchanged`、`legacy_hello_is_rejected_with_an_update_hint`、`wrong_proof_is_rejected_without_leaking_secrets`、`missing_proof_times_out_and_closes`、`malformed_handshake_lines_are_rejected`、`peer_closing_before_handshake_ends_is_rejected`、`fifth_failure_blocks_source_and_block_expires_with_clock`、`rejected_peer_does_not_displace_existing_wireless_client`、`uplink_bytes_after_proof_are_not_lost`、`preaccepted_connection_is_served_without_reconnecting`。
- `dx-input` 的 `tests/wireless_bind.rs` 用 `send_secure_record` 覆盖触控认证后的加密记录；`dx-lan` 存储测试覆盖 DPAPI 往返、旧明文迁移、解密失败降级。
- 安卓 JVM：`SecureStreamTest` 125 项（ChaCha20 帧/触控/解密流），`PairingVaultTest` 63 项（Keystore 封装、明文迁移、失败路径）。
- 真机验收（2026-12-31）：3.5.0 旧配置 `wireless.json` 首次启动即迁移为 `dpapi:v1:`；重新配对后无线投屏走 v2（电脑日志「手机握手通过」、手机日志 `v2 handshake sent; channel encrypted`），触控经加密通道点到「停止」；停止后重新打开手机 App 自动重连，以新随机数再次握手成功；USB 投屏与触控照常可用。
