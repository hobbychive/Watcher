# Third-party materials

The [bundled notices](../src-tauri/THIRD-PARTY-NOTICES.txt) are generated with `npm run notices`. The script groups identical notices and includes a package inventory with source links. These additional files cover notices distributed separately from installed packages.

| Files | Source |
| --- | --- |
| `Pretendard-OFL.txt` | [Pretendard 1.3.9](https://github.com/orioncactus/pretendard/blob/v1.3.9/LICENSE) |
| `WebView2-LICENSE.txt` and `WebView2-NOTICE.txt` | [Microsoft.Web.WebView2 1.0.3800.47](https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.3800.47) |
| `webview2-rs-LICENSE.txt` | [webview2-rs](https://github.com/wravery/webview2-rs/tree/edc2caf886175ccaebe86078c9cfe1ae2a187328) |
| `objc2-LICENSE.txt` | [objc2 license notes](https://github.com/madsmtm/objc2/blob/d7d2fa23ceaa5e6096c923b081040e5d81b3b9df/LICENSE.md) |
| `mac-notification-LICENSE.txt` | [mac-notification-sys](https://github.com/h4llow3En/mac-notification-sys/tree/84e2028314b03e481a7f6890973a992b0c733301) |

For the Windows cross-build, the release helper also copies the license for the LLVM-MinGW unwind runtime directly from that toolchain.
