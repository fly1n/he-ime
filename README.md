# 鹤提示 / He IME 0.1

Rust 原型，目标是固定小鹤音形 10.9.c 并增加最简编码提示。**不是已注册的 Windows TSF 输入法**。当前提供独立 GUI 和 CLI，用来验证引擎与提示行为；不能直接在 Word/浏览器等其他应用输入。系统级 TSF、安装注册、焦点与光标处理仍待实现。

## Windows 运行
安装 Rust stable、Visual Studio C++ Build Tools、Python 3 和 Git。PowerShell 在本目录执行：

```
git clone https://github.com/jqtmviyu/flypy.git vendor/flypy
python scripts/import_dictionary.py vendor/flypy
cargo test
cargo run --bin he-cli -- data/flypy.tsv
cargo run --features gui --bin he-preview -- data/flypy.tsv
```

首次导入后保留 vendor/flypy 和 data/flypy.lock.json，不再 pull。导入器验证版本标签并记录每个文件 SHA256；仓库提交尚未固定，首次 clone 的内容需自行确认。完整第三方词典没有随 ZIP 打包（当前环境无法下载）。演示数据仅为合成测试样本，不能当作官方码表。GUI 依赖首次构建需联网，运行可离线。`--full-char` 导入全码字；默认不导入该补充表，参考方案默认关闭全码字。符号与特殊编码只导入符合 ASCII 码规则的静态词条。

## 自定义词库（Windows）

打开 `Manage-HeIME-Codes.bat`，每行输入一个词和编码，例如 `升本 ugbf`。也可以导入 UTF-8 的 Rime `.dict.yaml`、`.txt` 或 `.tsv` 词库。点「保存并加载」后，内容会保存在 `%LOCALAPPDATA%\HeIME\custom.dict.yaml`；这是标准 Rime table dictionary 格式，可直接放进元书输入法的词库目录。已打开的应用从下一轮输入起读取新词，无需重新编译或关闭应用。

额外词追加到内置词库，重码时保留原有候选顺序。删除一行并保存即可移除该额外词。「重新读取」会把磁盘上的自定义词库载入编辑器。旧版 `%LOCALAPPDATA%\HeIME\extra-codes.tsv` 仍可读取，下一次保存会迁移到 Rime 格式。

## 行为
- 每个候选显示括号提示，前缀匹配灰色，否则完整最简码红色；$ 空格、; 次选、] 翻页、数字选字。
- 提示只优化该字词的正式编码路径，不把偶然出现在前缀候选中的数字选字作为最简码（否则形码学习会被短前缀选字替代）。等长路径优先匹配当前输入。
- 默认开启前缀候选以满足教学需求；参考 Rime 方案原本关闭 completion，这是明确的行为差异。候选按精确码优先、后续码字典序、同码导入顺序，非官方候选排序证明。
- 四码唯一自动上屏，重码选择、顶屏、Shift 切换（GUI 通过帧级修饰键检测，快速 Shift 可能漏检）、退格、取消、翻页。
- 目前缺少万能键、动态造词、全部标点与功能码、官方差分测试、真正 TSF、全码字动态开关。并非 100% 兼容。

## 后续 TSF 接入契约
Session 实例按 TSF context 独立保存；ITfKeyEventSink 处理按键及 Shift 按下/释放，ITfEditSession 在写锁中将 output 增量提交给当前文档，ITfComposition 管理预编辑，候选窗使用不激活的 HWND 并以 ITfContextView::GetTextExt 定位。候选逐行分开绘制文字和提示颜色；焦点离开即清除 composition，不使用全局键盘 hook 或 SendInput。需实现 COM class factory、TIP 注册与卸载、语言栏、x64/ARM64 及安全场景测试。参考 https://github.com/saschanaz/ime-rs 。

## 来源与测试
https://github.com/jqtmviyu/flypy （10.9.c 分类词库及配置），https://flypy.cc/help/ 。参考方案的排序与开关并不保证等同官方程序。当前环境没有 Rust/Cargo 及 Windows，Rust 测试和 GUI 未执行；Python 导入器可做语法检查。tests/engine.rs 包含提示、等长路径、选字的基础断言。没有安装程序或编译好的 DLL。
