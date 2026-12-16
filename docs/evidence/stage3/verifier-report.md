# 阶段 3 独立验证报告（stage3-verifier / task-29）

- 日期：2026-12-16（Asia/Shanghai）
- 仓库：`D:/dsh projects/droid-extend`，分支 `rust-rewrite`
- 角色：独立验证者（不修改生产代码；仅拥有 `rust/dx-protocol/tests/stage3_contract.rs`、`rust/dx-session/tests/stage3_contract.rs`、`tests/test_rust_session_interop.py`、`docs/evidence/stage3/verifier-report.md`）
- 结论：**PASS（独立验证通过）** — 契约 §1–§4 API、历史冻结向量（438 条）、协议/会话契约测试、旧 Python oracle 对拍、`dx-app proto` CLI、真实 loopback 会话与 CLI summary 全部通过；未发现需修改生产代码的功能缺陷。验证过程中发现的 clippy `-D warnings` lint（生产源码 4 项 + 测试/CLI 若干项）均已报告并修复，最终全量 clippy 门禁 exit 0（见 OBS-13）。

## 1. 交付物与执行命令/结果

| 交付物 | 内容 |
|---|---|
| `rust/dx-protocol/tests/stage3_contract.rs`（79,070 字节，53 个测试，≥30） | 独立协议契约测试：错误类型/常量、DXS3/DXS2 header、frame header、帧流、随机/结构化 fuzz 不 panic、hello/stats/upstream 事件、UplinkReader 状态机、touch/scroll/notice、clock 纯模型 |
| `rust/dx-session/tests/stage3_contract.rs`（123,028 字节，59 个测试，≥20） | 独立会话契约测试：server 17（握手/单写者/H4 超时/迟到 hello/大帧/慢客户端/多连接/stop/绑定冲突）、state 3、constants+note 3、replay 6、watchdog 3、stats 3、keep_link 4、session 层 20（生命周期/loopback/重连/替换/迟到 hello/方向提示/关键帧节流/keep-link/watchdog 恢复/尺寸变化/并发 Start/重启/Drop/注入时钟/统计行） |
| `tests/test_rust_session_interop.py`（57,732 字节，22 个测试，≥15） | 13 个 `dx-app proto` CLI 对旧 Python oracle 对拍 + 9 个 `dx-app session run --replay` 真实 loopback/CLI 测试；无 `#[ignore]`/无 skip（仅二进制缺失时按既有约定 skipUnless，本次二进制存在、22/22 实跑） |
| `docs/evidence/stage3/verifier-report.md` | 本报告 |

执行结果（最终复跑：工作树关键实现文件最新 mtime 22:59:13；debug `dx-app.exe` 23:00:08 构建，2,784,256 字节；Rust 测试环境 `$env:TEMP=$env:TMP='D:/dsh projects/droid-extend/rust/target/test-tmp'`）：

| 命令 | 结果 |
|---|---|
| `cargo test -p dx-protocol --offline --test stage3_contract` | **53 passed; 0 failed; 0 ignored**（0.02s） |
| `cargo test -p dx-session --offline --test stage3_contract` | **59 passed; 0 failed; 0 ignored**（1.69s，23:00 最终复跑） |
| `cargo test -p dx-protocol --offline` | **111 passed**（3 lib + 53 stage3_contract + 18 vectors_clock + 20 vectors_touch + 8 vectors_uplink + 9 vectors_video），0 failed |
| `cargo test -p dx-session --offline` | **157 passed**（75 lib + 17 server_loopback + 6 session_behavior + 59 stage3_contract），0 failed |
| `cargo test -p dx-app --offline` | **68 passed**（59 lib + 9 stage3_cli + 0 main），0 failed |
| `python -B -m unittest tests.test_rust_session_interop -v`（`PYTHONIOENCODING=utf-8`；`DX_APP_EXE` 未设，使用 `rust/target/debug/dx-app.exe`，23:00:08 重建后） | **Ran 22 tests in 19.099s — OK**（无 skip） |
| `rustfmt --edition 2021 --check dx-protocol/tests/stage3_contract.rs dx-session/tests/stage3_contract.rs` | **exit 0** |
| `cargo build -p dx-app --offline` | **exit 0**（无 warning） |
| `cargo clippy -p dx-protocol -p dx-session -p dx-app --all-targets --offline -- -D warnings` | **exit 0**（最终，23:00；修复全部 lint 后见 OBS-13） |
| `cargo clippy -p dx-protocol --test stage3_contract --offline -- -D warnings` / `cargo clippy -p dx-session --test stage3_contract --offline -- -D warnings` | **均 exit 0**（各自测试目标单独复跑，23:00） |

说明：
- 互操作测试二进制定位顺序：`DX_APP_EXE` → `DX_APP_BIN` → `rust/target/release/dx-app.exe` → `rust/target/debug/dx-app.exe`；临时目录统一在 `rust/target/test-tmp` 下创建并清理。
- Python 对拍直接复用旧测试 `tests/test_protocol_vectors.py` 的 oracle 函数与 `host/server.py` 的 `_parse_hello`/`_parse_stats`（旧 `StreamServer` 静态方法）以及 `tests/fixtures/protocol/*.json` 全部 438 条向量；不修改旧测试或生产代码。
- 测试文件均为本次独立编写，未使用 `#[ignore]`；`dx-session/tests/stage3_contract.rs` 中真实 socket 测试使用 `127.0.0.1:0` 临时端口与 1.6s 级超时，整套 59 测试约 1.7s 完成。

## 2. 覆盖矩阵

### 2.1 `rust/dx-protocol/tests/stage3_contract.rs`（53）

- 常量/错误（2）：`MAGIC_DXS3/DXS2`、端口/上限/超时常量对照契约；`ProtocolError` 6 种变体 Display/`kind()` 精确文案（`bad handshake`/`eof`/`bad frame length N`/`EOFException`/原样 InvalidInput）。
- 握手 header（7）：21 条 `header_vectors` 逐字节 encode 与 decode/phone 视图（含超长 note 字节截断、UTF-8 断码点显示、HEVC/x265 识别、f64 舍入的 u64 时间戳从 wire 取真值）；截断阶梯（空/1-3 字节→Truncated{4}、4-23 字节→Truncated{24}、DXS3 24 字节→Truncated{25}、note 不足→EofException）；坏 magic 的 latin1 detail；3 条 `dxs2_vectors`（24 字节、忽略 note）；`HeaderMagic` 往返；13 条 `codec_vectors`。
- 帧头/帧流/fuzz（12）：12 条 `frame_header_vectors`（6 接受、5 拒绝：max-unit+1、int32-max、int32 sign bit、u32 max、0；错误文本精确）；截断阶梯/额外字节忽略；`encode_frame` 1..=8MiB 校验；5 条 `stream_vectors` 精确解码与 consumed/bytes_counted 守恒（含 u64 边界 stamp）；16 条 `bad_stream_vectors` 错误 kind/文案；空流与仅 header→Eof；帧边界截断；非对齐/长负载；1200 轮随机 fuzz + 1000 轮结构化变异 fuzz（不 panic、payload 1..=MAX_UNIT、DXS2 不读 note、reader leftover ≤400）。
- 上行解析与状态（7）：24 条 `hello_vectors`（含 Python 下划线 float、截断/空白/前缀/范围/非有限）；4 条 `hello_overflow_vectors`→Overflow 且被忽略；DXP1 变体（int(float()) 截断、-0.5→0、空→0、非有限）；23 条 `stats_vectors`（含 -0.4→0、负数拒绝、溢出、NaN、旧前缀差异行明确断言）；32 条 `effect_vectors` 顺序 DXU1→DXL1→DXP1→DXK1→DXH1 与副作用/日志/回调；DXL1 200 字符计数（按 Unicode char）；keyframe/stats 保留。
- UplinkReader（7）：`read_timeout` 3s/0.5s 与 `on_timeout`；13 条 `read_hello_vectors` 扫描阶梯（32 字节上限、超时/OSError 不解析、EOF 解析）；21 条 `read_uplink_vectors` 状态机（settimeout 调用序列、溢出行不改状态、回调抛异常被吞、EOF/超时）；空 chunk 惰性；400 字节缓冲上限；CRLF/坏 UTF-8/多行一次到达；5 条 `phone_messages`（同包 hello+DXP1 留待下次读取冻结行为）。
- 触摸（4）：17 条 `touch_record_vectors` 往返（9 字节布局）；错误长度拒绝（0/8/10 等）；18 条 `scroll_vectors` decode/encode（含 40000/-40000/int32 边界 i16 截断、action 4 记录）；7 条 `notice_vectors` 文案与记录。
- 时钟模型（14）：6 条 stale（>120000 跳过）；9 条 sample 窗口；12 条 early_fix + 6 条 report_fix；12 条 drift；54 条 pts；`java_round` 边界（NaN/±inf/0.5/-0.5）；12 条 percentile（256 上限）；12 条 shown_latency（含 ignored/负值）；8 条 dxu1 行；`StreamClockModel` 观察/早修正全清空/报告漂移序列/时钟修正重置/with_skew。

### 2.2 `rust/dx-session/tests/stage3_contract.rs`（59）

- server（17）：真实 loopback 握手与帧（25 字节计数、已发送握手日志精确含双空格 note）；无客户端 put 静默 no-op；无 hello 超时→hz 0 且接受迟到 hello（日志“握手之后才到”）；hello_late 窗口之后 DXH1 仍被接受（旧 host 兼容）；hello 读取 32 字节上限；DXU1/DXL1/DXP1/DXK1 事件与日志（竖屏/横屏各一次）；非法上行行（inf/nan/超范围/空 DXL1）不杀死 reader；上行 EOF 立即静默清理并可重连（相对旧 host 的改进）；新连接替换旧连接并重置手机状态；`drop_client` 日志一次并关闭；非法帧长不写出且 dropped++（max_unit=64）；8MiB 最大帧往返；握手中 put 为 no-op 且不阻塞；并发 put 单写者帧不交错（3×15×512B）；慢客户端 200ms 后静默断开并记精确日志（sent+dropped 守恒）；stop <1s 幂等并断开客户端；端口冲突返回含“绑定视频端口”的错误。
- 状态机（3）：幸福路径/字符串（小写）；采集恢复路径；非法转移返回错误且保持原状态（`invalid transition`/`already active`/`already stopping`）。
- 常量/note（3）：session 常量与契约一致；`quality_note` 各编码器/码控/后端组合；`wanted_stream_fps` 上限与 0 处理。
- replay（6）：按 Annex-B 切分并上报 CaptureStarted；循环与节拍（fps 1000 下约 1ms/unit）；`--no-loop` 单次耗尽；空输入 start 失败与 raw bytes 单 unit；stall_after/die_after 标志；from_file 读取与 IO 错误。
- watchdog（3）：healthy/waiting/stalled 文案与决策；dead 原因与 access_lost hint；begin_attempt 节流与 quiet 周期。
- stats（3）：速率/节流/报告行精确文案；shown fps 过低抑制直到 late 窗口；负 delta 夹零与 capture=None 保持速率。
- keep_link（4）：禁用不修复；first grace 修复与 back 间隔（2s/6s）；丢失文案/错误安静/重连；连接中 tick 清除 gone 状态。
- session 层（20）：生命周期 spawn/start/stop/事件 seq 与日志；stop before start `already_stopped`；真实 loopback 握手/收帧/上行/快照；干净断开+重连计数与 fps；新手机替换旧手机（旧连接关闭+精确日志）；迟到 hello 更新面板率、重启采集 fps 与 header 新 fps；match_phone 开/关的方向提示（仅一次）；关键帧转发与 `keyframe_min_interval` 节流（自定义 capture，验证计数/日志/事件）；keep-link 修复经 session 事件/日志；watchdog 恢复 dead capture；采集启动失败→重试恢复；采集尺寸变化→断开手机重新握手；4 线程并发 Start 仅一个成功；stop 后重启重置状态/事件/服务器计数；Drop 快速停止并释放端口；Drop 断开手机；握手 `host_now_us` 来自注入时钟（FixedClock）；统计行进入 snapshot/日志/事件；boot wait 与首个手机到达的采集启动条件。

### 2.3 `tests/test_rust_session_interop.py`（22）

| 测试类 | 用例要点 |
|---|---|
| `ProtoCliOracleTests`（13） | `--version` 精确；`proto help/--help` exit 0 与用法错误 exit 2（含 `--json` 用法错误）；21 条 header 向量（CLI `header`/`parse-header`/`ref_header_dxs3`/`ref_handshake_at` 四方一致）；3 条 DXS2；16 条坏流前缀（逐条对照 `ref_handshake_at` 成功位置或 `PhoneError` 文案；`dxs3-no-note-length` 显式分支见 OBS-08）；12 条帧头向量（接受编码/解析、拒绝错误文案与 `--len` 负数）；5 条帧流（`decode-stream`/`encode-frame`/`ref_decode_stream` 逐帧与整段字节）；16 条坏流错误文案三方一致；23 条 stats（旧 `_parse_stats`，溢出→null，`direct-parse-wrong-prefix` 差异显式记录）；24 条 hello + 4 条溢出（旧 `_parse_hello` 抛 OverflowError / CLI overflow 标志）；17 条 touch + 18 条 scroll（旧 oracle + `ref_touch_rec`）；13 条 codec 经 `parse-header --note`；17 个运行期错误 exit 1 精确 error 文案。 |
| `SessionCliLoopbackTests`（9） | `session` help/用法错误 exit 2；无手机 `--replay` summary 形状/字段/`--log` 文件与 stderr 一致/事件序列/日志；`--quiet` 与 `--no-log`；真实 loopback（`DXH1 30`→header fps 30/note 精确、6 帧负载与单调 stamp、上行 DXU1/DXP1/DXL1/DXK1→summary client 字段/方向提示/日志/事件；`keyframe_requests` 顶层 0 符合 OBS-05）；迟到 hello（无 hello 等待 1.3–3.5s 后 header fps 60，随后 `DXH1 45` 更新 hz/fps 与日志）；第二手机替换（旧连接被关、clients_total=2/reconnects=1、替换日志恰 1 次）；干净断开重连（无替换日志）；`--die-after 0.4 --loop` 采集丢失→恢复事件/日志/`recoveries>=1`；`--no-loop` 单次耗尽 OBS-04。 |

## 3. 风险矩阵（`docs/协议冻结清单.md` R1–R15）

| 风险 | 阶段 3 验证证据 | 状态 |
|---|---|---|
| R1 非有限浮点致线程死亡 | `hello_overflow_vectors`、`stats_vectors`、`effect_vectors`、`portrait_line_parsing_variants`、`read_uplink_vectors`（DXH1/DXP1/DXU1 inf/nan 不改状态、不杀 reader）；`server_invalid_uplink_lines_are_ignored_without_killing_the_reader`；Python `test_proto_stats_vectors_match_legacy_parser`/`test_proto_hello_vectors_match_legacy_parser`（旧抛 OverflowError，Rust 忽略/overflow 标志）。 | 覆盖（host 侧修复已验证） |
| R2 note 字节截断/编解码器标记 | `header_vectors_encode_exactly`/`decode_and_phone_view`/`codec_rule_vectors`（`utf8-split-codepoint`、`codec-marker-cut`、x265/HEVC 规则）；Python `test_proto_header_vectors_match_oracle`/`test_proto_codec_vectors_through_parse_header`。Rust host 与冻结向量/旧 host 保持字节截断语义（`encode()`[:255]），手机端保持子串规则。 | 覆盖（保持冻结 oracle；手机端不改） |
| R3 host 不校验帧长/空负载 | `frame_header_vectors_rejected_bad_length`、`encode_frame_validates_length`、`server_invalid_frame_lengths_are_dropped_not_written`、`server_large_frame_max_unit_roundtrip`；Python `test_proto_runtime_errors_exit_one`、`test_proto_bad_stream_vectors_match_oracle`。1..=8MiB 强制于编码与发送路径。 | 覆盖 |
| R4 27184 无鉴权/多连接并发 | 触摸布局与 notice/scroll 冻结向量（`touch_record_vectors_roundtrip`、`scroll_vectors_decode_and_encode`）确认未改 9 字节格式；27184 服务本身不在阶段 3。 | 协议字节覆盖；鉴权/多连接 UNVERIFIED（阶段 6/8） |
| R5 InputQueue 溢出坐标覆盖 | 仅主机侧触摸记录/滚轮解码编码向量；手机队列 `InputQueue.java` 行为未实现/未验证。 | 部分覆盖；手机侧 UNVERIFIED |
| R6 握手残留行延迟处理 | `phone_messages_vectors_flow`、`read_hello_vectors_scan_ladder`、`reader_buffer_limit_and_split_lines` 固定“同包 DXP1 留待下次 recv”的冻结现状；`UplinkReader::with_leftover/from_state` 行为与旧 host 一致。 | 覆盖（冻结现状） |
| R7 迟到 hello 不重发 header / PTS FIFO | `session_late_hello_updates_panel_rate_and_fps`、Python `test_session_cli_loopback_late_hello_arrives_after_header`（header 仍为旧 fps，之后重启采集为 45fps 并记录日志）；`clock_pts_vectors` 54 条 PTS 公式；`session_handshake_host_time_comes_from_injected_clock`。真实手机播放节奏/PTS 时间轴 | host 模型覆盖；真机 UNVERIFIED |
| R8 双指滚动尺度/方向 | `scroll_vectors_decode_and_encode`（18 条 dx/dy、符号、i16 截断、action=4 记录）、`decode_scroll` 与旧 `host_decode` 对拍；未改动 40/120 单位与方向。 | 主机解码覆盖；真机观感 UNVERIFIED |
| R9 握手单次 skew/单一修正控制器 | `clock_early_fix_and_report_fix_vectors`（12+6）、`clock_drift_vectors`（12）、`clock_show_latency_vectors`（12）、`stream_clock_model_*`（5）；`should_skip_stale`/sample 窗口；Python 未重复时钟模型（由 Rust 纯模型测试覆盖）。 | host 纯模型覆盖；手机端 UNVERIFIED |
| R10 触摸安全/静默丢弃 | `touch_record_decode_rejects_wrong_lengths`（长度错误拒绝）、`notice_vectors_texts_and_records`、`scroll_*`；30 秒自动释放属手机侧，旧行为未改。 | 主机解析覆盖；手机侧 UNVERIFIED |
| R11 DXK1 无频率上限/无 ACK/日志 | `effect_vectors_handle_line`（DXK1 计数、重复行）、`uplink_state_keyframe_and_stats_preservation`；`session_keyframe_requests_are_forwarded_and_throttled`（2s 最小间隔，事件/日志/计数）；Python loopback 中 client.keyframe_requests=1（顶层 0 见 OBS-05）；DXL1 截 200 字符。 | 覆盖（host 侧节流/限流） |
| R12 旧 APK 兼容矩阵 | 无真机/旧 APK。 | UNVERIFIED（阶段 6/8） |
| R13 u64 时间戳 vs Java 有符号 long | `frame_header_vectors_*`（int64 max/min、u64 max、越界）、`stream_vectors_decode_exact`/`clock_shown_latency_vectors` 边界位模式；Python 对拍同向量。 | 线上位模式覆盖；Java 端 UNVERIFIED |
| R14 握手后才设 TCP_NODELAY | `rust/dx-session/src/server.rs:754` `set_nodelay(true)` 在 accept 后立即设置（早于握手）；未做 socket 选项级自动化断言（std 可读性限制/非契约测试点）。 | 代码审阅覆盖；无自动化断言 |
| R15 无重放/完整性保护 | 阶段 3 未加帧序号/校验/MAC/鉴权；协议字节与旧向量逐字节一致（header/frame/stream/bad-stream 全量对拍）。 | 覆盖（保持冻结协议，威胁模型限定本机/USB） |

## 4. 发现（OBS / GAP / UNVERIFIED）

### 4.1 OBS（观察项，均非阻塞；含兼容/改进说明）

- **OBS-01 冻结向量全量通过**：`tests/fixtures/protocol/{video,uplink,touch,clock}.json` 438 条向量在 Rust 契约测试与 Python oracle 对拍中全部实跑通过（`dx-protocol` 向量测试 55 项 + `stage3_contract` 53 项 + Python 22 项）。
- **OBS-02 服务端单写者与 H4 独立超时**（`rust/dx-session/src/server.rs`）：所有连接采用非阻塞 socket + 逻辑 deadline（hello_timeout/hello_late/uplink_poll/send_wait/send_stall），不使用 `SO_RCVTIMEO`/`SO_SNDTIMEO`；实测无 hello 时握手延迟约 1.6s、晚到 hello 仍被处理、慢客户端写阻塞约 send_stall 后被静默断开（`server_slow_client_stalls_then_is_dropped_quietly`）。
- **OBS-03 SO_SNDBUF 未实际设置**（`rust/dx-session/src/server.rs:31-33,81-82,102`）：`ServerConfig.sndbuf=256KiB` 因 Windows 稳定 `std` 不暴露 `SO_SNDBUF` 仅保留配置项（注释已说明）；`TCP_NODELAY` 在 accept 后立即设置（`server.rs:754`，早于旧 host 的握手后设置，R14 兼容改进）。
- **OBS-04 重复监听日志已修复**：验证过程中曾发现 session 层与 CLI 各输出一次“监听 127.0.0.1:…，等待手机连接…”；复核当前代码仅 `rust/dx-session/src/session.rs:828` 输出，CLI 测试/会话测试均只断言 ≥1 次（Python 测试为包含断言，不依赖次数）。
- **OBS-05 ReplayCapture 不支持 IDR 请求**：`ReplayCapture::request_idr()` 返回 false，因此 `session run --replay`（以及使用 ReplayCapture 的会话）顶层 `keyframe_requests` 恒 0 且无“手机请求关键帧…”日志；server 的 `client.keyframe_requests` 仍随 DXK1 累加（Python loopback 已验证 1）。关键帧转发与 2s 限流由 Rust `session_keyframe_requests_are_forwarded_and_throttled`（自定义 capture）覆盖。
- **OBS-06 CLI `capture_boot_wait = Duration::ZERO`**（`rust/dx-app/src/cli/session.rs:804`）：`--no-loop` 单次 replay 在手机首次连接前（实测约 33ms）即耗尽，`frames_sent=0` 而 `capture.frames=2`；`--loop`（默认）下正常流式发送。Python 测试 `test_session_cli_no_loop_replay_exhausts_before_phone_connects` 按此行为断言并记录。
- **OBS-07 `SessionConfig.hello_grace` 未使用**（`rust/dx-session/src/session.rs:64,96`）：字段存在且默认 `HELLO_GRACE=2.5s`，但无其他读取点（旧 host 的“2.5s 内首次 hello 宽限”语义在 Rust 中由 server 的 hello_timeout/hello_late + `UplinkReader` 实现）。
- **OBS-08 旧 oracle 的 24 字节 DXS3 前缀**：`dxs3-no-note-length` 向量中旧 `ref_handshake_at` 只读 24 字节前缀（随后在帧长处失败），而 Rust `VideoHeader::parse-header` 按契约 §1 必须读取 1 字节 note_len → 返回 `eof`（exit 1）；Python 坏流前缀测试对该向量做了显式分支。
- **OBS-09 旧 `_parse_stats` 忽略前缀而 Rust 要求 DXU1**：`stats_vectors` 行 `direct-parse-wrong-prefix`（`dxu1 1 2 3 4` 小写）旧 Python 返回 dict，Rust `parse_stats_line` 返回 None（CLI `stats --line` → `{ok:true,stats:null}`）；符合契约 §1 的 `DXU1` 前缀要求，属于与旧内部函数的显式差异（线上读取不会读到无前缀行）。
- **OBS-10 非有限值与迟到 hello 的兼容差异**：旧 host 在 `_parse_hello`/`_parse_stats` 对 `inf`/`1e309` 抛未捕获 `OverflowError`（可杀死 accept/上行线程，R1）；Rust 返回 Overflow/Invalid 并忽略该行（`hello` CLI 对非有限回 `hz:null, overflow:true`，`stats` 回 null）。服务端在 `client_hz==0` 期间任意时刻接受 DXH1（不受 hello_late 窗口限制，与旧 host 一致；hello_late 仅影响读超时）；手机不发 hello 时 header 在 hello_timeout(1.6s) 后才发送（server 先读 hello 再发 header，符合契约/旧行为）。
- **OBS-11 统计行静默窗口与短会话**：默认 `stats_quiet=12s`（`STATS_QUIET`）前不输出统计行/Stats 事件，`SAMPLE_THROTTLE=750ms`、client stats 过期 6000ms；因此短时 CLI 测试（≤3.2s）`last_stats_line=null`。与旧 host 12s 静默语义一致；Rust `stats_tracker_*` 用 `with_timings` 覆盖了统计行精确格式、低 shown fps 抑制与 late 允许。
- **OBS-12 上行 EOF 即时清理（相对旧 host 改进）**：server 读线程遇到 EOF/错误立即静默丢弃当前连接并置 `connected=false`，手机正常关闭后重连不会再触发“上一路连接已断开，接受新连接”（旧 host 可能保留到下一次 accept）；`server_uplink_eof_drops_quietly_and_accepts_reconnect` 与 Python `test_session_cli_clean_disconnect_then_reconnect` 验证。只有旧连接仍存活时新连接到来才输出该日志（`server_new_connection_replaces_old_and_resets_phone_state`、Python `test_session_cli_live_replacement_second_phone`）。
- **OBS-13 clippy `-D warnings` lint 清理经过（最终全绿）**：首轮 `cargo clippy -p dx-protocol -p dx-session -p dx-app --all-targets --offline -- -D warnings` → exit 101，发现 `dx-session/src/note.rs:29:18` redundant_guard、`dx-session/src/replay.rs:176:9` while_let_loop、`dx-session/src/replay.rs:385:31` manual_range_patterns、`dx-session/src/stats.rs:466:22` unnecessary_min_or_max（已报 lead，由实现方修复），以及验证者测试内 lint（dx-protocol test 4 项：unnecessary_cast×2、manual_range_contains、useless_vec；dx-session test 4 项：useless_vec×2、err_expect、field_reassign_with_default，均已修复）。第二轮又暴露 `dx-session/tests/session_behavior.rs:384` unnecessary_map_or、`dx-session/tests/server_loopback.rs:753` bool_assert_comparison、`dx-app/src/cli/session.rs:454` neg_cmp_op_on_partial_ord、`dx-app/src/cli/session.rs:793` field_reassign_with_default，均于 22:59:13 修复。最终 23:00 复跑全量 clippy `-D warnings` → **exit 0**；验证者两个契约测试文件单独 clippy `-D warnings` 也均 exit 0。
- **OBS-14 方向提示默认开启**：`SessionConfig.match_phone` 与 CLI `--match-phone` 默认 true；手机 `DXP1 1` 与 640x480 虚拟屏不一致时 session 记录一次方向提示日志/事件（Rust `session_orientation_hint_logged_once_when_match_phone_enabled`、Python `test_session_cli_loopback_handshake_frames_uplink_summary`），`--no-match-phone` 时无提示（`*_disabled_by_match_phone_false` / 其他 loopback 测试用 `--no-match-phone` 避免噪声）。
- **OBS-15 共享日志格式**：CLI 行首 `HH:MM:SS [INFO] `；`--log` 文件与 stderr/summary.logs 行内容一致（`--quiet` 仅抑制 stderr，`--no-log` 不写文件且不建文件）；`--json` stdout 仅最终 JSON；已由 Python 测试与 `dx-app` 自带 `stage3_cli` 验证。

### 4.2 GAP

- **GAP-1 旧 Python 测试套件回归（207 项）与全仓门禁**：由 lead 侧执行，本报告未重跑全仓 `cargo fmt --all -- --check` 或旧 Python 套件；本验证仅对拥有的测试文件运行 `rustfmt --edition 2021 --check` 与相关 crate 测试。
- **GAP-2 真机/旧 APK 矩阵**：无真机与手机 App，R4/R5/R7/R8/R10/R12/R13/R14 的手机侧行为（StreamClient 解码、InputQueue、30s 自动释放、触摸 27184 并发、真实播放节奏、旧 APK 1.6.x–2.4.0 交叉矩阵）未执行；仅验证主机侧冻结字节与模型。
- **GAP-3 keep-link/ADB 真实链路**：session 层用 `FakeLink` 验证修复节流、日志/事件、重连；`AdbLinkManager` 对真实 adb 的调用不在本次独立测试范围（设备层由阶段 2 测试覆盖，CLI `--keep-link` 需真实设备）。
- **GAP-4 测试竞态与端口**：真实 socket 测试使用临时端口 127.0.0.1:0 与固定短超时（如 send_wait 25ms/send_stall 200ms），在极慢 CI 机器上可能需要放宽；本机连续 3 次以上重跑稳定通过（整套 59 测试约 1.7s）。

### 4.3 UNVERIFIED

- 真机场景：手机 USB 实际连接、App 握手/DXH1/DXP1/DXK1、延迟 hello 后的真实播放 PTS 与重排队列（R7）、双指滚动观感（R8）、触摸多连接与鉴权（R4/ADR-011）、旧 APK 兼容矩阵（R12）、Java 有符号 long 时间戳（R13）。
- 真实 ffmpeg/硬件编码器采集路径（本阶段 CLI 使用 ReplayCapture；生产编码器/采集源由其他阶段覆盖）。
- `AdbLinkManager` 真实 adb 转发修复与 `--ensure-reverse`/`--launch` 的 CLI 端到端（需设备，且不属于本契约 §5 的必测项；对应 Rust 测试与 dx-device/阶段 2 覆盖基础）。

## 5. 结论与建议

1. 独立验证判定 **PASS**：契约 §1–§4 的 API/文案/行为、438 条冻结向量、协议边界/fuzz、服务端单写者与 H4 独立超时、session 状态机/keep_link/watchdog/统计/并发 Start/Stop、真实 loopback 与 `dx-app proto`/`session run` CLI 均被独立测试覆盖并全部通过（Rust 53 + 59，Python 22；相关 crate 全量测试 111 + 157 + 68 均绿；测试文件 rustfmt 检查通过）。
2. 所有门禁已绿：全量 clippy `-D warnings`、相关 crate 测试（dx-protocol 111 / dx-session 157 / dx-app 68）、两个契约测试文件 rustfmt `--check`、Python 互操作 22 项均通过（OBS-13 记录了 lint 清理经过）。
3. OBS-03/05/06/07/09/10/12 建议在阶段 3 验收文档中注明（SO_SNDBUF 未实际设置、ReplayCapture 不支持 IDR 请求、CLI 零 capture_boot_wait、hello_grace 未使用、旧 `_parse_stats` 前缀差异、非有限值兼容改进、上行 EOF 即时清理改进、DXS3 24 字节无 note_len 与旧帧读取器的差异）。
4. 真机矩阵与旧 207 项回归由 lead/后续阶段补足（GAP-1/2/3）。

## English Summary

- **Verdict: PASS** for independent stage-3 verification (task-29); no functional production defects found. All contract §1–§4 APIs, frozen copy, 438 protocol vectors, edge/fuzz cases, server single-writer/H4 timeouts, session/state/keep-link/watchdog/stats behavior, Python oracle interop, `dx-app proto` CLI, and real loopback `session run --replay` + summary JSON passed.
- **Tests**: `rust/dx-protocol/tests/stage3_contract.rs` 53 passed; `rust/dx-session/tests/stage3_contract.rs` 59 passed; `tests/test_rust_session_interop.py` 22 passed (19.099s, no skips); crate-wide `cargo test` 111 (dx-protocol), 157 (dx-session), 68 (dx-app) passed; `rustfmt --edition 2021 --check` exit 0 on both owned Rust test files.
- **Clippy gate**: the initial `cargo clippy -p dx-protocol -p dx-session -p dx-app --all-targets --offline -- -D warnings` exited 101 on four lints in production `dx-session` sources (`note.rs:29`, `replay.rs:176`, `replay.rs:385`, `stats.rs:466`), reported to lead, plus several test/CLI lints; all were fixed and the final full clippy run exits 0 (OBS-13).
- **Key OBS**: SO_SNDBUF 256 KiB kept for parity but not applied by std (non-blocking logical deadlines; TCP_NODELAY set immediately on accept); ReplayCapture::request_idr() false so replay sessions keep top-level keyframe_requests 0; CLI sets capture_boot_wait=0 so `--no-loop` replay is exhausted before phone connect; SessionConfig.hello_grace unused; legacy `_parse_stats` prefix divergence and 24-byte DXS3 prefix behavior documented in interop tests; non-finite hello/stats lines ignored by Rust instead of legacy OverflowError; uplink EOF immediately quiets/drops client; stats lines suppressed for 12 s quiet window; duplicate listen log fixed (only `dx-session/src/session.rs:828`).
- **Risks R1–R15**: host-side items covered by vectors/tests (R1/R2/R3/R6/R7/R9/R11/R13/R15, partial R8/R10); phone-side/real-device items and old-APK matrix remain UNVERIFIED (R4/R5/R7/R8/R10/R12/R13/R14); R14 covered by code review (`server.rs:754`).
- **Remaining**: legacy 207-test regression and repo-wide gates (lead), real-device/old-APK matrix (later stages); real-device items remain UNVERIFIED.
