# Niveta-neo

中文增强与自动化 fork，上游为 [`keyarr/niveta`](https://github.com/keyarr/niveta)。

## 相对上游的改动

1. **简体中文正常显示**（`de98383`）
   - 上游 UI 只打包 Inter / JetBrains Mono，没有 CJK 字形；其按需加载 CJK 字体的逻辑只查找桌面字体路径，Android 上全部落空，中文显示为方框 `□□□`。
   - 修复：`crates/text/src/cjk.rs` 增加 Android `/system/fonts` 字体发现（Noto Sans CJK / NotoSansSC / DroidSansFallback / Source Han 等，覆盖简繁日韩）。
   - `crates/ui-egui/src/cjk_fonts.rs` 在 Android 构建中把内置精简字体作为首选 CJK 回退；`assets/fonts/NivetaCJK-UI.ttf` 是 Noto Sans CJK SC 的子集（约 800 KB，覆盖全部界面翻译字符），保证即使 ROM 精简了系统字体，界面中文也不会变方框。界面之外的任意汉字仍由系统字体兜底。

2. **Android 15/16/17 状态栏与导航栏沉浸式**（`5b3d7a0`）
   - 上游 targetSdk 较低，Android 15+ 不会自动启用 edge-to-edge，系统栏保持不透明、内容被内缩。
   - 修复：`apps/niveta-android/src/immersive.rs` 通过 `AndroidApp::set_window_flags` 让画布延伸到系统栏后方，并通过 JNI 把状态栏/导航栏设为透明、关闭三键导航栏的对比度蒙层；旧 API 用 `setSystemUiVisibility` 兜底。所有调用均为 best-effort，JNI 失败不影响启动。

## 自动化

| Workflow | 触发 | 作用 |
|---|---|---|
| `sync-upstream.yml` | 每天 03:17 UTC（北京 11:17）或手动 | 拉取 `upstream/main` 合并到 `main`；**冲突时保留本 fork 的定制文件**；同步上游版本号（`Cargo.toml`/`Cargo.lock`）；重新生成 `UPSTREAM_CHANGES.md`；推送并触发 APK 构建。 |
| `build-android.yml` | 同步成功后 / 核心文件 push / 手动 | 构建 arm64 release APK，用仓库 Secrets 中的签名密钥签名，发布到 GitHub Releases（tag `v<version>-neo`）。 |

### 冲突保护

`scripts/sync-upstream.sh` 中的 `LOCAL_FILES` 列出了本 fork 拥有的文件；合并冲突时对它们执行 `git checkout --ours`，确保上游更新不会覆盖中文与沉浸式修复。其余文件正常合并上游改动。

### 签名密钥

首次配置需向仓库添加 4 个 Actions Secrets（本仓库已设置）：

- `SIGNING_KEYSTORE`：JKS 文件的 base64 文本
- `SIGNING_STOREPASS` / `SIGNING_KEYPASS`：keystore / key 密码
- `SIGNING_ALIAS`：key 别名

生成示例：

```sh
keytool -genkeypair -keystore signing.jks -alias neo -keyalg RSA -keysize 2048 -validity 10000
base64 -w0 signing.jks   # 填入 SIGNING_KEYSTORE
```

## 本地构建

```sh
export ANDROID_HOME=/path/to/android-sdk
rustup target add aarch64-linux-android
cargo install xbuild --locked
bash scripts/prepare-android-env.sh
cargo xtask android build --release
bash scripts/sign-apk.sh target/x/release/android/niveta-android.apk my.apk
```
