#!/usr/bin/env node
/**
 * Generates `src/lib/emojiCatalog.ts` from Unicode Emoji and CLDR data
 * (`emoji-test.txt`, `annotations/en.xml`, `annotations/zh.xml`,
 * `annotationsDerived/en.xml`, `annotationsDerived/zh.xml`) plus curated
 * typographic/technical Unicode symbols.
 *
 * Data license: Unicode Terms of Use / Unicode Data License.
 * See `docs/THIRD_PARTY.md`.
 */

import { writeFileSync } from "node:fs";
import { resolve } from "node:path";

const BASE_CLDR = "https://raw.githubusercontent.com/unicode-org/cldr/main";
// Upgrade the repertoire after checking glyphs on both desktop engines.
// CLDR main may list characters before system emoji fonts can display them.
const EMOJI_VERSION = "17.0";
const URLS = {
  emojiTest: `https://www.unicode.org/Public/${EMOJI_VERSION}.0/emoji/emoji-test.txt`,
  en: `${BASE_CLDR}/common/annotations/en.xml`,
  zh: `${BASE_CLDR}/common/annotations/zh.xml`,
  enDerived: `${BASE_CLDR}/common/annotationsDerived/en.xml`,
  zhDerived: `${BASE_CLDR}/common/annotationsDerived/zh.xml`,
};

const SKIN_TONES = new Set([0x1f3fb, 0x1f3fc, 0x1f3fd, 0x1f3fe, 0x1f3ff]);

// Preserve the picker’s existing exclusions for system emoji font compatibility.
const DEFERRED_EMOJI_GLYPHS = new Set([
  "\u{1FAEA}", // Distorted Face (Emoji 17.0)
  "\u{1FAEF}", // Fight Cloud (Emoji 17.0)
  "\u{1FAC8}", // Hairy Creature (Emoji 17.0)
  "\u{1F9D1}\u200D\u{1FA70}", // Ballet Dancer (Emoji 17.0)
]);

const GROUP_MAP = new Map([
  ["Smileys & Emotion", "smileys"],
  ["People & Body", "people"],
  ["Animals & Nature", "animals"],
  ["Food & Drink", "food"],
  ["Travel & Places", "travel"],
  ["Activities", "activities"],
  ["Objects", "objects"],
  ["Symbols", "symbols"],
  ["Flags", "flags"],
]);

function decodeXmlEntities(text) {
  return text
    .replace(/&amp;/g, "&")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'");
}

function stripFe0f(str) {
  return str.replace(/\uFE0F/g, "");
}

function parseAnnotationsXml(xml, target) {
  const re = /<annotation cp="([^"]+)"(?: type="([^"]+)")?>([^<]*)<\/annotation>/g;
  let match;
  while ((match = re.exec(xml)) !== null) {
    const cp = decodeXmlEntities(match[1]);
    const type = match[2] ?? "keywords";
    const body = decodeXmlEntities(match[3]).trim();
    if (!body) continue;
    const key = stripFe0f(cp);
    let entry = target.get(key);
    if (!entry) {
      entry = { tts: "", keywords: [] };
      target.set(key, entry);
    }
    if (type === "tts") {
      if (!entry.tts) entry.tts = body;
    } else {
      const parts = body
        .split("|")
        .map((part) => part.trim())
        .filter(Boolean);
      for (const part of parts) {
        if (!entry.keywords.includes(part)) entry.keywords.push(part);
      }
    }
  }
}

function hasSkinTone(codePoints) {
  return codePoints.some((cp) => SKIN_TONES.has(cp));
}

function stripSkinTones(codePoints) {
  return codePoints.filter((cp) => !SKIN_TONES.has(cp));
}

function titleCase(text) {
  return text.replace(/(^|\s)([a-z])/g, (_, pre, ch) => `${pre}${ch.toUpperCase()}`);
}

/**
 * Curated Unicode symbols (non-emoji typographic, arrow, math, keycap,
 * geometric, and Greek/superscript characters) matching Raycast's Symbols.
 * Format: [char, enName, zhName, category, extraKeywords]
 */
const CURATED_SYMBOLS = [
  // Arrows
  ["←", "Leftwards Arrow", "向左箭头", "arrows", "left arrow back prev 左 箭头 返回"],
  ["→", "Rightwards Arrow", "向右箭头", "arrows", "right arrow next forward 右 箭头 前进"],
  ["↑", "Upwards Arrow", "向上箭头", "arrows", "up arrow top 上 箭头"],
  ["↓", "Downwards Arrow", "向下箭头", "arrows", "down arrow bottom 下 箭头"],
  ["↔", "Left Right Arrow", "左右箭头", "arrows", "horizontal both 双向 左右 箭头"],
  ["↕", "Up Down Arrow", "上下箭头", "arrows", "vertical both 双向 上下 箭头"],
  ["↖", "North West Arrow", "左上箭头", "arrows", "top left diagonal home 左上 斜箭头"],
  ["↗", "North East Arrow", "右上箭头", "arrows", "top right external link 右上 外链 斜箭头"],
  ["↘", "South East Arrow", "右下箭头", "arrows", "bottom right end 右下 斜箭头"],
  ["↙", "South West Arrow", "左下箭头", "arrows", "bottom left 左下 斜箭头"],
  ["↩", "Leftwards Arrow with Hook", "回车换行箭头", "arrows", "return enter reply undo 回车 回复 撤销"],
  ["↪", "Rightwards Arrow with Hook", "右折箭头", "arrows", "forward redo 转发 重做"],
  ["↵", "Downwards Arrow with Corner Leftwards", "回车符号", "arrows", "enter return newline 回车 换行"],
  ["⇐", "Leftwards Double Arrow", "向左双箭头", "arrows", "implies double left 双线 左"],
  ["⇒", "Rightwards Double Arrow", "向右双箭头", "arrows", "implies therefore double right 推导 双线 右"],
  ["⇑", "Upwards Double Arrow", "向上双箭头", "arrows", "double up 双线 上"],
  ["⇓", "Downwards Double Arrow", "向下双箭头", "arrows", "double down 双线 下"],
  ["⇔", "Left Right Double Arrow", "等价双箭头", "arrows", "iff equivalent 等价 当且仅当"],
  ["⇄", "Rightwards Arrow Over Leftwards Arrow", "交换箭头", "arrows", "swap exchange 交换 互换"],
  ["⇅", "Upwards Arrow Leftwards of Downwards Arrow", "上下交换箭头", "arrows", "sort swap 排序 上下"],
  ["↺", "Anticlockwise Open Circle Arrow", "逆时针旋转", "arrows", "undo refresh rotate 撤销 逆时针"],
  ["↻", "Clockwise Open Circle Arrow", "顺时针旋转", "arrows", "reload refresh redo 刷新 顺时针"],
  ["➜", "Heavy Round-Tipped Rightwards Arrow", "粗向右箭头", "arrows", "next go 箭头 下一步"],
  ["➤", "Black Rightwards Arrowhead", "实心右箭头", "arrows", "bullet pointer 指示 箭头"],
  ["⟶", "Long Rightwards Arrow", "长向右箭头", "arrows", "long arrow maps 映射 长箭头"],
  ["⟵", "Long Leftwards Arrow", "长向左箭头", "arrows", "long left arrow 长左箭头"],
  ["⟷", "Long Left Right Arrow", "长双向箭头", "arrows", "long bidirectional 长双向"],
  ["↦", "Rightwards Arrow from Bar", "映射箭头", "arrows", "maps to function 映射 函数"],

  // Keys & Technical
  ["⌘", "Command Key", "Command 键", "technical", "cmd command mac apple clover 花键 命令键"],
  ["⌥", "Option Key", "Option 键", "technical", "opt option alt mac 选件键"],
  ["⌃", "Control Key", "Control 键", "technical", "ctrl control caret 控制键"],
  ["⇧", "Shift Key", "Shift 键", "technical", "shift upper 上档键"],
  ["⇪", "Caps Lock", "大写锁定", "technical", "caps lock 大写锁定"],
  ["⌫", "Delete Backward", "退格键", "technical", "backspace delete 退格 删除"],
  ["⌦", "Delete Forward", "向前删除键", "technical", "forward delete 删除"],
  ["⎋", "Escape Key", "Esc 键", "technical", "esc escape 退出键"],
  ["⇥", "Tab Key", "Tab 键", "technical", "tab indent 制表符 缩进"],
  ["⇤", "Backtab Key", "反向 Tab 键", "technical", "shift tab 反向缩进"],
  ["⏎", "Return Symbol", "回车键", "technical", "return enter 回车"],
  ["⌤", "Enter Key", "小键盘回车", "technical", "enter numpad 输入键"],
  ["⇞", "Page Up", "向上翻页", "technical", "page up pgup 上翻页"],
  ["⇟", "Page Down", "向下翻页", "technical", "page down pgdn 下翻页"],
  ["␣", "Open Box Space", "空格符号", "technical", "space blank 空格"],
  ["", "Apple Logo", "苹果标志", "technical", "apple mac logo 苹果"],
  ["⌨", "Keyboard", "键盘符号", "technical", "keyboard typing 键盘"],
  ["⏏", "Eject Symbol", "推出符号", "technical", "eject media 弹出 推出"],
  ["⏻", "Power Symbol", "电源符号", "technical", "power shutdown 电源 开关"],
  ["⏾", "Power Sleep Symbol", "睡眠符号", "technical", "sleep standby 睡眠 休眠"],
  ["⌕", "Telephone Recorder Search", "搜索符号", "technical", "search find 查找 搜索"],
  ["⌘", "Place of Interest", "命令键", "technical", "cmd"], // deduped below
  ["⌀", "Diameter Sign", "直径符号", "technical", "diameter 直径"],
  ["⌂", "House Symbol", "主页符号", "technical", "home 主页"],
  ["⌧", "Clear Key", "清除键", "technical", "clear 清除"],
  ["␛", "Symbol for Escape", "ESC 控制符", "technical", "escape ascii"],

  // Math & Currency
  ["±", "Plus-Minus Sign", "正负号", "math", "plus minus 加减 正负"],
  ["×", "Multiplication Sign", "乘号", "math", "multiply times cross 乘 叉"],
  ["÷", "Division Sign", "除号", "math", "divide division 除"],
  ["≠", "Not Equal To", "不等于", "math", "not equal neq 不等"],
  ["≈", "Almost Equal To", "约等于", "math", "approx approximately 约等 近似"],
  ["≡", "Identical To", "恒等于", "math", "identical congruent 恒等 全等"],
  ["≤", "Less-Than or Equal To", "小于等于", "math", "less equal lte 小于等于"],
  ["≥", "Greater-Than or Equal To", "大于等于", "math", "greater equal gte 大于等于"],
  ["∞", "Infinity", "无穷大", "math", "infinity forever 无穷 无限"],
  ["∑", "N-Ary Summation", "求和符号", "math", "sum sigma 求和 总和"],
  ["∏", "N-Ary Product", "连乘符号", "math", "product pi 连乘"],
  ["√", "Square Root", "平方根", "math", "sqrt root radical 根号 开方"],
  ["∛", "Cube Root", "立方根", "math", "cbrt cube root 三次根号"],
  ["∂", "Partial Differential", "偏微分", "math", "partial derivative 偏导"],
  ["∫", "Integral", "积分符号", "math", "integral calculus 积分"],
  ["∆", "Increment Delta", "增量", "math", "delta change diff 变化量 增量"],
  ["∇", "Nabla", "梯度算子", "math", "nabla gradient 梯度"],
  ["∈", "Element Of", "属于", "math", "in element set 属于 集合"],
  ["∉", "Not an Element Of", "不属于", "math", "not in 不属于"],
  ["∩", "Intersection", "交集", "math", "intersection set 交集"],
  ["∪", "Union", "并集", "math", "union set 并集"],
  ["⊂", "Subset Of", "真子集", "math", "subset 子集"],
  ["⊆", "Subset of or Equal To", "子集", "math", "subset equal 子集"],
  ["∅", "Empty Set", "空集", "math", "empty null set 空集"],
  ["∀", "For All", "任意", "math", "for all universal 全称 任意"],
  ["∃", "There Exists", "存在", "math", "exists 存在"],
  ["¬", "Not Sign", "逻辑非", "math", "not negation 逻辑非"],
  ["∧", "Logical And", "逻辑与", "math", "and conjunction 逻辑与"],
  ["∨", "Logical Or", "逻辑或", "math", "or disjunction 逻辑或"],
  ["⊕", "Circled Plus", "异或", "math", "xor direct sum 异或"],
  ["⊥", "Up Tack Perpendicular", "垂直", "math", "perpendicular ortho 垂直"],
  ["∥", "Parallel To", "平行", "math", "parallel 平行"],
  ["∠", "Angle", "角", "math", "angle 角度"],
  ["°", "Degree Sign", "度", "math", "degree celsius fahrenheit 温度 度数"],
  ["℃", "Degree Celsius", "摄氏度", "math", "celsius temp 摄氏度 温度"],
  ["℉", "Degree Fahrenheit", "华氏度", "math", "fahrenheit temp 华氏度"],
  ["′", "Prime", "分 / 撇", "math", "prime minute feet 分 撇"],
  ["″", "Double Prime", "秒 / 双撇", "math", "double prime second inch 秒"],
  ["‰", "Per Mille Sign", "千分号", "math", "permille 千分比"],
  ["‱", "Per Ten Thousand Sign", "万分号", "math", "basis point 万分比"],
  ["∴", "Therefore", "所以", "math", "therefore 所以"],
  ["∵", "Because", "因为", "math", "because 因为"],
  ["∝", "Proportional To", "正比于", "math", "proportional 正比"],
  ["¥", "Yen / Yuan Sign", "人民币 / 日元", "math", "rmb cny jpy yuan yen currency 人民币 日元 货币"],
  ["$", "Dollar Sign", "美元符号", "math", "usd dollar money currency 美元 货币"],
  ["€", "Euro Sign", "欧元符号", "math", "eur euro currency 欧元 货币"],
  ["£", "Pound Sign", "英镑符号", "math", "gbp pound sterling currency 英镑 货币"],
  ["¢", "Cent Sign", "美分符号", "math", "cent currency 分"],
  ["₩", "Won Sign", "韩元符号", "math", "krw won currency 韩元"],
  ["₹", "Indian Rupee Sign", "印度卢比", "math", "inr rupee currency 卢比"],
  ["₽", "Ruble Sign", "俄罗斯卢布", "math", "rub ruble currency 卢布"],
  ["₿", "Bitcoin Sign", "比特币符号", "math", "btc bitcoin crypto 比特币"],
  ["฿", "Thai Baht Sign", "泰铢符号", "math", "thb baht currency 泰铢"],
  ["₫", "Dong Sign", "越南盾", "math", "vnd dong currency 越南盾"],
  ["₴", "Hryvnia Sign", "格里夫纳", "math", "uah currency"],
  ["₺", "Turkish Lira Sign", "土耳其里拉", "math", "try lira currency 里拉"],
  ["₪", "New Sheqel Sign", "谢克尔", "math", "ils shekel currency"],

  // Punctuation & Typography
  ["—", "Em Dash", "破折号", "punctuation", "em dash long hyphen 破折号 长横线"],
  ["–", "En Dash", "连接号", "punctuation", "en dash range 短破折号 范围"],
  ["…", "Horizontal Ellipsis", "省略号", "punctuation", "ellipsis dots 省略号"],
  ["·", "Middle Dot", "间隔号", "punctuation", "middot interpunct dot 中点 间隔号"],
  ["•", "Bullet", "项目符号圆点", "punctuation", "bullet dot list 圆点 列表"],
  ["◦", "White Bullet", "空心圆点", "punctuation", "hollow bullet 空心点"],
  ["‣", "Triangular Bullet", "三角项目符号", "punctuation", "triangle bullet 三角点"],
  ["§", "Section Sign", "章节符号", "punctuation", "section law 章节 节号"],
  ["¶", "Pilcrow Sign", "段落符号", "punctuation", "paragraph pilcrow 段落"],
  ["†", "Dagger", "剑号脚注", "punctuation", "dagger footnote 脚注"],
  ["‡", "Double Dagger", "双剑号脚注", "punctuation", "double dagger footnote 双脚注"],
  ["©", "Copyright Sign", "版权符号", "punctuation", "copyright 版权"],
  ["®", "Registered Sign", "注册商标", "punctuation", "registered trademark 注册商标"],
  ["™", "Trade Mark Sign", "商标符号", "punctuation", "trademark tm 商标"],
  ["℗", "Sound Recording Copyright", "录音版权", "punctuation", "phonogram copyright 录音版权"],
  ["№", "Numero Sign", "编号符号", "punctuation", "number no 编号 号码"],
  ["«", "Left-Pointing Double Angle Quote", "左双书名号", "punctuation", "guillemet quote 双尖引号"],
  ["»", "Right-Pointing Double Angle Quote", "右双书名号", "punctuation", "guillemet quote 双尖引号"],
  ["‹", "Single Left-Pointing Angle Quote", "左单尖引号", "punctuation", "single guillemet"],
  ["›", "Single Right-Pointing Angle Quote", "右单尖引号", "punctuation", "single guillemet"],
  ["“", "Left Double Quotation Mark", "左双引号", "punctuation", "left quote 左引号"],
  ["”", "Right Double Quotation Mark", "右双引号", "punctuation", "right quote 右引号"],
  ["‘", "Left Single Quotation Mark", "左单引号", "punctuation", "left single quote 左单引号"],
  ["’", "Right Single Quotation Mark", "右单引号", "punctuation", "apostrophe right single quote 右单引号"],
  ["「", "Left Corner Bracket", "左直角引号", "punctuation", "cjk quote corner 直角引号"],
  ["」", "Right Corner Bracket", "右直角引号", "punctuation", "cjk quote corner 直角引号"],
  ["『", "Left White Corner Bracket", "左空心直角引号", "punctuation", "cjk double quote 双直角引号"],
  ["』", "Right White Corner Bracket", "右空心直角引号", "punctuation", "cjk double quote 双直角引号"],
  ["【", "Left Black Lenticular Bracket", "左实心方括号", "punctuation", "cjk bracket 粗方括号"],
  ["】", "Right Black Lenticular Bracket", "右实心方括号", "punctuation", "cjk bracket 粗方括号"],
  ["《", "Left Double Angle Bracket", "左书名号", "punctuation", "book title 书名号"],
  ["》", "Right Double Angle Bracket", "右书名号", "punctuation", "book title 书名号"],
  ["¡", "Inverted Exclamation Mark", "倒感叹号", "punctuation", "spanish exclamation 倒感叹号"],
  ["¿", "Inverted Question Mark", "倒问号", "punctuation", "spanish question 倒问号"],
  ["‽", "Interrobang", "疑问感叹号", "punctuation", "interrobang 叹问号"],
  ["※", "Reference Mark", "参考标记", "punctuation", "reference note kome 参考 注意"],
  ["⁂", "Asterism", "三星号", "punctuation", "asterism section break"],
  ["¦", "Broken Bar", "断竖线", "punctuation", "broken bar pipe"],

  // Geometric & Dingbats
  ["★", "Black Star", "实心星", "geometric", "star solid rating 星星 评分"],
  ["☆", "White Star", "空心星", "geometric", "star outline 星星 空心"],
  ["✦", "Black Four Pointed Star", "实心四角星", "geometric", "sparkle four star 四角星"],
  ["✧", "White Four Pointed Star", "空心四角星", "geometric", "sparkle outline 四角星"],
  ["✓", "Check Mark", "对勾", "geometric", "check tick done ok 对勾 完成"],
  ["✔", "Heavy Check Mark", "粗对勾", "geometric", "heavy check tick 粗勾"],
  ["✕", "Multiplication X", "叉号", "geometric", "cross close cancel x 叉 关闭"],
  ["✖", "Heavy Multiplication X", "粗叉号", "geometric", "heavy cross x 粗叉"],
  ["✗", "Ballot X", "手写叉号", "geometric", "ballot cross fail 叉"],
  ["✘", "Heavy Ballot X", "粗手写叉号", "geometric", "heavy ballot cross 粗叉"],
  ["☐", "Ballot Box", "未选中复选框", "geometric", "checkbox unchecked todo 复选框 待办"],
  ["☑", "Ballot Box with Check", "已选中复选框", "geometric", "checkbox checked done 已完成 复选框"],
  ["☒", "Ballot Box with X", "打叉复选框", "geometric", "checkbox crossed 取消"],
  ["●", "Black Circle", "实心圆", "geometric", "circle solid dot 实心圆"],
  ["○", "White Circle", "空心圆", "geometric", "circle outline 空心圆"],
  ["◎", "Bullseye", "同心圆", "geometric", "bullseye target 同心圆"],
  ["◉", "Fisheye", "实心同心圆", "geometric", "radio selected 单选圆"],
  ["◐", "Circle with Left Half Black", "半黑圆", "geometric", "half circle contrast 半圆"],
  ["■", "Black Square", "实心方块", "geometric", "square solid 方块"],
  ["□", "White Square", "空心方块", "geometric", "square outline 空心方块"],
  ["▪", "Black Small Square", "小实心方块", "geometric", "small square 小方块"],
  ["▫", "White Small Square", "小空心方块", "geometric", "small outline square 小空心方块"],
  ["◆", "Black Diamond", "实心菱形", "geometric", "diamond solid 菱形"],
  ["◇", "White Diamond", "空心菱形", "geometric", "diamond outline 空心菱形"],
  ["❖", "Black Diamond Minus White X", "装饰菱形", "geometric", "ornament diamond 花菱形"],
  ["▲", "Black Up-Pointing Triangle", "实心上三角", "geometric", "triangle up 上三角"],
  ["△", "White Up-Pointing Triangle", "空心上三角", "geometric", "triangle up outline 空心三角"],
  ["▼", "Black Down-Pointing Triangle", "实心下三角", "geometric", "triangle down 下三角"],
  ["▽", "White Down-Pointing Triangle", "空心下三角", "geometric", "triangle down outline"],
  ["◀", "Black Left-Pointing Triangle", "实心左三角", "geometric", "triangle left 左三角"],
  ["▶", "Black Right-Pointing Triangle", "实心右三角", "geometric", "triangle right play 播放 右三角"],
  ["♥", "Black Heart Suit", "红桃 / 实心心形", "geometric", "heart love card 爱心 红桃"],
  ["♡", "White Heart Suit", "空心心形", "geometric", "heart outline 空心爱心"],
  ["♦", "Black Diamond Suit", "方块花色", "geometric", "diamond suit card 方片"],
  ["♠", "Black Spade Suit", "黑桃花色", "geometric", "spade suit card 黑桃"],
  ["♣", "Black Club Suit", "梅花花色", "geometric", "club suit card 梅花"],
  ["♪", "Eighth Note", "八分音符", "geometric", "music note 音符 音乐"],
  ["♫", "Beamed Eighth Notes", "连音符", "geometric", "music notes 音符 音乐"],
  ["♬", "Beamed Sixteenth Notes", "十六分音符", "geometric", "music notes 音符"],
  ["♭", "Music Flat Sign", "降号", "geometric", "flat music 降调"],
  ["♯", "Music Sharp Sign", "升号", "geometric", "sharp music 升调"],
  ["☀", "Black Sun with Rays", "太阳符号", "geometric", "sun light mode 太阳"],
  ["☁", "Cloud", "云朵符号", "geometric", "cloud weather 云"],
  ["☂", "Umbrella", "雨伞符号", "geometric", "umbrella rain 雨伞"],
  ["❄", "Snowflake", "雪花符号", "geometric", "snowflake winter 雪花"],
  ["✿", "Black Florette", "小花符号", "geometric", "flower florette 花朵"],
  ["❀", "White Florette", "空心小花", "geometric", "flower outline 空心花"],

  // Greek, Superscripts & Fractions
  ["α", "Greek Small Letter Alpha", "阿尔法 α", "greek", "alpha greek 希腊字母 阿尔法"],
  ["β", "Greek Small Letter Beta", "贝塔 β", "greek", "beta greek 希腊字母 贝塔"],
  ["γ", "Greek Small Letter Gamma", "伽马 γ", "greek", "gamma greek 希腊字母 伽马"],
  ["δ", "Greek Small Letter Delta", "德尔塔 δ", "greek", "delta greek 希腊字母 德尔塔"],
  ["ε", "Greek Small Letter Epsilon", "艾普西隆 ε", "greek", "epsilon greek 希腊字母"],
  ["ζ", "Greek Small Letter Zeta", "泽塔 ζ", "greek", "zeta greek 希腊字母"],
  ["η", "Greek Small Letter Eta", "伊塔 η", "greek", "eta greek 希腊字母"],
  ["θ", "Greek Small Letter Theta", "西塔 θ", "greek", "theta angle greek 希腊字母"],
  ["λ", "Greek Small Letter Lambda", "拉姆达 λ", "greek", "lambda function greek 希腊字母"],
  ["μ", "Greek Small Letter Mu", "缪 μ / 微", "greek", "mu micro greek 微 希腊字母"],
  ["π", "Greek Small Letter Pi", "圆周率 π", "greek", "pi circle greek 圆周率 派"],
  ["ρ", "Greek Small Letter Rho", "柔 ρ", "greek", "rho density greek 希腊字母"],
  ["σ", "Greek Small Letter Sigma", "西格玛 σ", "greek", "sigma std greek 希腊字母"],
  ["τ", "Greek Small Letter Tau", "陶 τ", "greek", "tau greek 希腊字母"],
  ["φ", "Greek Small Letter Phi", "斐 φ", "greek", "phi golden greek 希腊字母"],
  ["ψ", "Greek Small Letter Psi", "普西 ψ", "greek", "psi greek 希腊字母"],
  ["ω", "Greek Small Letter Omega", "欧米伽 ω", "greek", "omega greek 希腊字母"],
  ["Δ", "Greek Capital Letter Delta", "大写德尔塔 Δ", "greek", "Delta change greek 大写 德尔塔"],
  ["Θ", "Greek Capital Letter Theta", "大写西塔 Θ", "greek", "Theta greek"],
  ["Λ", "Greek Capital Letter Lambda", "大写拉姆达 Λ", "greek", "Lambda greek"],
  ["Π", "Greek Capital Letter Pi", "大写派 Π", "greek", "Pi greek"],
  ["Σ", "Greek Capital Letter Sigma", "大写西格玛 Σ", "greek", "Sigma sum greek"],
  ["Φ", "Greek Capital Letter Phi", "大写斐 Φ", "greek", "Phi greek"],
  ["Ψ", "Greek Capital Letter Psi", "大写普西 Ψ", "greek", "Psi greek"],
  ["Ω", "Greek Capital Letter Omega", "欧姆 / 欧米伽 Ω", "greek", "Omega ohm greek 欧姆"],
  ["⁰", "Superscript Zero", "上标 0", "greek", "sup0 superscript 上标 零"],
  ["¹", "Superscript One", "上标 1", "greek", "sup1 superscript 上标 一"],
  ["²", "Superscript Two", "平方 / 上标 2", "greek", "sup2 squared superscript 平方 上标"],
  ["³", "Superscript Three", "立方 / 上标 3", "greek", "sup3 cubed superscript 立方 上标"],
  ["⁴", "Superscript Four", "上标 4", "greek", "sup4 superscript 上标"],
  ["⁵", "Superscript Five", "上标 5", "greek", "sup5 superscript 上标"],
  ["⁶", "Superscript Six", "上标 6", "greek", "sup6 superscript 上标"],
  ["⁷", "Superscript Seven", "上标 7", "greek", "sup7 superscript 上标"],
  ["⁸", "Superscript Eight", "上标 8", "greek", "sup8 superscript 上标"],
  ["⁹", "Superscript Nine", "上标 9", "greek", "sup9 superscript 上标"],
  ["₀", "Subscript Zero", "下标 0", "greek", "sub0 subscript 下标"],
  ["₁", "Subscript One", "下标 1", "greek", "sub1 subscript 下标"],
  ["₂", "Subscript Two", "下标 2", "greek", "sub2 subscript 下标"],
  ["₃", "Subscript Three", "下标 3", "greek", "sub3 subscript 下标"],
  ["½", "Vulgar Fraction One Half", "二分之一", "greek", "half 1/2 fraction 分数 一半"],
  ["⅓", "Vulgar Fraction One Third", "三分之一", "greek", "third 1/3 fraction 分数"],
  ["⅔", "Vulgar Fraction Two Thirds", "三分之二", "greek", "two thirds 2/3 fraction 分数"],
  ["¼", "Vulgar Fraction One Quarter", "四分之一", "greek", "quarter 1/4 fraction 分数"],
  ["¾", "Vulgar Fraction Three Quarters", "四分之三", "greek", "three quarters 3/4 fraction 分数"],
  ["⅛", "Vulgar Fraction One Eighth", "八分之一", "greek", "eighth 1/8 fraction 分数"],
];

async function fetchText(url) {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`HTTP ${res.status} for ${url}`);
  return res.text();
}

async function main() {
  console.log("Fetching Unicode Emoji and CLDR data...");
  const [emojiTest, enXml, zhXml, enDerivedXml, zhDerivedXml] = await Promise.all([
    fetchText(URLS.emojiTest),
    fetchText(URLS.en),
    fetchText(URLS.zh),
    fetchText(URLS.enDerived),
    fetchText(URLS.zhDerived),
  ]);

  const enMap = new Map();
  const zhMap = new Map();
  parseAnnotationsXml(enXml, enMap);
  parseAnnotationsXml(enDerivedXml, enMap);
  parseAnnotationsXml(zhXml, zhMap);
  parseAnnotationsXml(zhDerivedXml, zhMap);

  // First pass: collect all base emojis and detect which ones have skin-tone variants.
  let currentGroup = null;
  const baseEntries = [];
  const baseByStripped = new Map();
  const skinToneSupportedKeys = new Set();

  for (const rawLine of emojiTest.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;
    if (line.startsWith("# group:")) {
      const groupName = line.slice("# group:".length).trim();
      currentGroup = GROUP_MAP.get(groupName) ?? null;
      continue;
    }
    if (line.startsWith("#")) continue;
    if (!currentGroup) continue;

    const semi = line.indexOf(";");
    const hash = line.indexOf("#");
    if (semi < 0 || hash < 0) continue;
    const status = line.slice(semi + 1, hash).trim();
    if (status !== "fully-qualified") continue;

    const hexParts = line.slice(0, semi).trim().split(/\s+/);
    const codePoints = hexParts.map((h) => Number.parseInt(h, 16));
    const char = String.fromCodePoint(...codePoints);
    if (DEFERRED_EMOJI_GLYPHS.has(char)) continue;

    if (hasSkinTone(codePoints)) {
      // Mark the corresponding base emoji (stripped of skin tones & FE0F) as skin-tone-capable.
      // Only mark single-skin-tone variants (not multi-person mixed skin tones) if the base exists.
      const baseCps = stripSkinTones(codePoints).filter((cp) => cp !== 0xfe0f);
      const baseKey = String.fromCodePoint(...baseCps);
      skinToneSupportedKeys.add(baseKey);
      continue;
    }

    const comment = line.slice(hash + 1).trim();
    // Format: "<emoji> E1.0 grinning face"
    const eMatch = comment.match(/E\d+(?:\.\d+)?\s+(.+)$/);
    const fallbackName = eMatch ? eMatch[1].trim() : "";
    const key = stripFe0f(char);
    if (baseByStripped.has(key)) continue;

    const enAnn = enMap.get(key);
    const zhAnn = zhMap.get(key);
    const enName = titleCase(enAnn?.tts || fallbackName || char);
    const zhName = zhAnn?.tts || "";

    // Merge compact bilingual keywords (deduped, concise).
    const kwSet = new Set();
    if (zhName) kwSet.add(zhName);
    for (const kw of (zhAnn?.keywords ?? []).slice(0, 6)) {
      if (kw !== zhName) kwSet.add(kw);
    }
    for (const kw of (enAnn?.keywords ?? []).slice(0, 5)) {
      const lower = kw.toLowerCase();
      if (lower !== enName.toLowerCase()) kwSet.add(lower);
    }

    const entry = {
      char,
      enName,
      zhName,
      category: currentGroup,
      keywords: Array.from(kwSet).join(" "),
      key,
      isSymbol: false,
      supportsSkinTone: false,
    };
    baseByStripped.set(key, entry);
    baseEntries.push(entry);
  }

  // Second pass: mark skin-tone support for entries whose single-tone variant exists
  // and where inserting a single tone modifier produces a valid Unicode emoji sequence.
  let skinCount = 0;
  for (const entry of baseEntries) {
    if (skinToneSupportedKeys.has(entry.key)) {
      // Skip multi-person couple/family ZWJ emojis that require 2 distinct skin tones to change cleanly,
      // keeping single-actor emojis (hands, faces, professions, gestures, sports, people).
      const cps = Array.from(entry.char, (c) => c.codePointAt(0));
      const zwjCount = cps.filter((cp) => cp === 0x200d).length;
      if (zwjCount <= 1) {
        entry.supportsSkinTone = true;
        skinCount++;
      }
    }
  }

  // Add curated symbols, deduplicating by exact character so text-presentation
  // symbols (e.g. `©`, `→`, `✓`) coexist with FE0F emoji variants (`©️`, `➡️`, `✔️`).
  const seenSymbolChars = new Set(baseEntries.map((e) => e.char));
  const symbolEntries = [];
  for (const [char, enName, zhName, category, extraKeywords] of CURATED_SYMBOLS) {
    if (seenSymbolChars.has(char)) continue;
    seenSymbolChars.add(char);
    symbolEntries.push({
      char,
      enName,
      zhName,
      category,
      keywords: extraKeywords,
      isSymbol: true,
      supportsSkinTone: false,
    });
  }

  // Compact tuple representation:
  // [char, enName, zhName, category, keywords, flags]
  // flags bitmask: 1 = supportsSkinTone, 2 = isSymbol
  const allTuples = [...baseEntries, ...symbolEntries].map((item) => {
    const flags = (item.supportsSkinTone ? 1 : 0) | (item.isSymbol ? 2 : 0);
    return flags > 0
      ? [item.char, item.enName, item.zhName, item.category, item.keywords, flags]
      : [item.char, item.enName, item.zhName, item.category, item.keywords];
  });

  const outPath = resolve("src/lib/emojiCatalog.ts");
  const header = `// Auto-generated by scripts/generate-emoji-data.mjs from Unicode Emoji ${EMOJI_VERSION} and CLDR annotations.
// Do not edit manually. License: Unicode Data License (see docs/THIRD_PARTY.md).

export type RawEmojiTuple =
  | readonly [char: string, enName: string, zhName: string, category: string, keywords: string]
  | readonly [char: string, enName: string, zhName: string, category: string, keywords: string, flags: number];

export const RAW_EMOJI_CATALOG: readonly RawEmojiTuple[] = `;

  const body = JSON.stringify(allTuples) + ";\n";
  writeFileSync(outPath, header + body, "utf8");

  console.log(
    `Generated ${outPath}: ${baseEntries.length} emojis (${skinCount} skin-tone capable) + ${symbolEntries.length} symbols = ${allTuples.length} total (${(Buffer.byteLength(header + body) / 1024).toFixed(1)} KB)`,
  );
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
