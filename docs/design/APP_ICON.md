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
