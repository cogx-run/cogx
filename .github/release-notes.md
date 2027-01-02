## 下载

- Windows（x64 绿色版）：解压 `CogX-<版本>-windows-x64.zip`，双击运行其中的 `CogX.exe`。
- macOS（Apple Silicon）：解压 `CogX-<版本>-macos-arm64.zip`，把 `CogX.app` 拖入「应用程序」。

## 首次打开提示

- Windows：当前版本未签名，首次运行可能触发 SmartScreen，请点击「更多信息 → 仍要运行」。
- macOS：当前版本为 ad-hoc 签名且未公证，首次打开请右键点击 `CogX.app` 并选择「打开」；或在终端执行：
  `xattr -dr com.apple.quarantine /Applications/CogX.app`

## 校验文件

每个压缩包旁都附带同名 `.sha256` 文件，格式为 `<哈希>  <文件名>`：

- Windows PowerShell：`Get-FileHash .\CogX-<版本>-windows-x64.zip -Algorithm SHA256`
- macOS：`shasum -a 256 CogX-<版本>-macos-arm64.zip`

## 数据位置

覆盖或更新程序不会影响 `~/.cogx_global` 与工作区数据。
