# Flickdash 品牌图标

品牌图形沿用最初的简约版：白色圆角底板，前倾 9° 的 F，断开的短横。没有浮雕、颗粒和金属反光。

![浅色与深色主搜索标志](SEARCH_MARK_MATERIAL.png)

## 主搜索框

浅色为黑 F 白底，深色为白 F 深灰底。切换跟随 Flickdash 的实际生效主题，手动指定主题时以 Flickdash 为准。

![浅色主搜索框](SEARCH_MARK_LIGHT.png)

![深色主搜索框](SEARCH_MARK_DARK.png)

主搜索标志为 28px，两侧各收回 2px，输入文字起点保持不变。跟随系统时，系统外观变化会即时更新图标。

## 设置与关于页

设置侧栏「关于」22px，关于页 84px，均使用浅色白底黑 F，与其它银白系统图标保持一致，不随主题变化。

![关于页](ABOUT_MARK_LIGHT.png)

## 实现约束

- 图标只在 `src/components/icons/Artwork.tsx` 的 `brandMark` 中绘制，`Artwork name="about"` 是唯一入口。
- 只有主搜索框传入 `brandPlacement="search"`。其他位置不传该参数，保持白底黑 F。
- 字形轮廓必须与 `src/assets/flickdash-mark.svg` 一致：同一组三个矩形、同一 `skewX(-9)`、同一短横位置。`src/__tests__/artwork.test.mjs` 会比对两者。
- 禁止加入浮雕、投影、金属渐变、颗粒噪点或多层描边。底板只用一层明度渐变和一条极淡描边。
- 32px 及以下把 F 放大 10%，让小尺寸下的笔画保持清晰。

## 立体版本存档

曾做过一版曲面渲染的立体图标，放在 [mockups/relief](mockups/relief/) 作为参考，未接入应用。渲染脚本为该目录下的 `render-brand.mjs`，输出同样是存档，不参与构建。

## 应用图标（打包用）

打包图标和应用内标志是两套资产：字形一致，但打包图标是带圆角和阴影的 Dock 砖，几何不同。

| 文件 | 用途 |
|---|---|
| `src-tauri/icons/app-icon.svg` | 标准母版，128px 及以上 |
| `src-tauri/icons/app-icon-small.svg` | 小尺寸母版，16–64px：笔画 96→112、断口 38→64（1024 画布），字形放大到 433×464 |
| `src-tauri/icons/layers/*.svg` | Icon Composer 前景图层源文件，满铺方角、无底板、无阴影 |
| `src-tauri/icons/icon.icon/` | Icon Composer 分层包（`icon.json` + `Assets/*.png`） |
| `src-tauri/icons/icon.icns`、`icon.ico`、`32x32.png` 等 | 由 `npm run icon:app` 生成，不要手改 |

- 重新生成用 `npm run icon:app`（`scripts/make-app-icons.mjs`）：用 `tauri icon -p` 光栅化两个母版，`iconutil` 组装 icns，再写 ico 与分层包图层。
- **不要**对 `src-tauri/icons/` 直接跑 `npx tauri icon`：它只用单个母版覆盖全部尺寸，会丢掉小尺寸母版。
- `scripts/make-icon.mjs` 是早期占位生成器，产物已被取代，不要运行。
- Windows Store 的 `Square*.png` 与 `StoreLogo.png` 仍是标准母版渲染，未接入小尺寸母版。

## macOS 26+ 分层图标

`bundle.icon` 里的 `icons/icon.icon` 由 Tauri 调 `actool` 编译成 `Assets.car` 并写入 `CFBundleIconName`（资源名 `icon`），旧系统继续用 `icon.icns`。

- 打包机需要 Xcode 26 及以上（actool ≥ 26）。当前 `xcode-select` 指向 CommandLineTools，打包时要设 `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`，否则 Tauri 会跳过 `Assets.car` 只发 icns。
- 图层必须满铺方角、不带圆角和阴影，圆角由系统遮罩生成。HIG 指出预置遮罩会影响系统高光并让边缘发锯。
- 外观：采用与 SayMint、RimeFlow、Sonivela 统一的 A1 家族色板。扁平母版浅色为 `#FFFFFF → #ECECEF` 底板（10% 黑边）配 `#242428 → #0A0A0C` 字形，应用内主搜索框深色为 `#2E2F34 → #1A1B1F` 底板配白色字形；分层包浅色白底黑 F、深色 `#24252A` 底白 F、着色外观用 `mono.png`。
- 保持扁平：`specular`、`translucency`、`shadow` 全部关闭，与应用内标志的克制风格一致。
- 字形按 `1024 / 824` 放大，使分层图标里字形占可见砖高的比例与扁平版一致（约 51.6%）。
