export type CalculatorOpKey =
  | "calculator.op.sum"
  | "calculator.op.difference"
  | "calculator.op.product"
  | "calculator.op.quotient"
  | "calculator.op.modulo"
  | "calculator.op.power"
  | "calculator.op.expression";

export interface ExpressionToken {
  id: string;
  text: string;
  isOperator: boolean;
}

export function parseCalculatorAnswer(title: string): string {
  const trimmed = title.trim();
  return trimmed.startsWith("=") ? trimmed.slice(1).trim() : trimmed;
}

export function formatCalculatorNumber(raw: string): string {
  const cleaned = raw.trim();
  if (!cleaned) return raw;
  if (/^-?\d+(?:\.\d+)?$/.test(cleaned)) {
    const negative = cleaned.startsWith("-");
    const unsigned = negative ? cleaned.slice(1) : cleaned;
    const [intPart, fracPart] = unsigned.split(".");
    const grouped = intPart.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
    return `${negative ? "-" : ""}${grouped}${fracPart !== undefined ? `.${fracPart}` : ""}`;
  }
  return cleaned;
}

export function tokenizeExpression(expression: string): ExpressionToken[] {
  const tokens: ExpressionToken[] = [];
  const compact = expression.replace(/\s+/g, "");
  let buffer = "";
  let bufferStart = 0;
  for (let index = 0; index < compact.length; index += 1) {
    const char = compact[index];
    const prev = index > 0 ? compact[index - 1] : "";
    const isBinaryMinus = char === "-" && index > 0 && /[\d)]/.test(prev);
    if (char === "*" || char === "/" || char === "+" || char === "%" || char === "^" || isBinaryMinus) {
      if (buffer) {
        tokens.push({ id: `n-${bufferStart}-${buffer}`, text: buffer, isOperator: false });
        buffer = "";
      }
      const displayOp =
        char === "*" ? "×" : char === "/" ? "÷" : char === "-" ? "−" : char;
      tokens.push({ id: `o-${index}-${displayOp}`, text: displayOp, isOperator: true });
      bufferStart = index + 1;
    } else {
      if (!buffer) bufferStart = index;
      buffer += char;
    }
  }
  if (buffer) {
    tokens.push({ id: `n-${bufferStart}-${buffer}`, text: buffer, isOperator: false });
  }
  return tokens;
}

export function detectOperationKey(expression: string): CalculatorOpKey {
  const compact = expression.replace(/\s+/g, "");
  let depth = 0;
  let topOp: string | null = null;
  for (let index = 0; index < compact.length; index += 1) {
    const char = compact[index];
    if (char === "(") {
      depth += 1;
      continue;
    }
    if (char === ")") {
      depth = Math.max(0, depth - 1);
      continue;
    }
    if (depth !== 0) continue;
    const prev = index > 0 ? compact[index - 1] : "";
    const isBinaryMinus = char === "-" && index > 0 && /[\d)]/.test(prev);
    if (char === "+" || isBinaryMinus || char === "*" || char === "/" || char === "%" || char === "^") {
      if (topOp !== null && topOp !== char) {
        return "calculator.op.expression";
      }
      topOp = char;
    }
  }
  switch (topOp) {
    case "+":
      return "calculator.op.sum";
    case "-":
      return "calculator.op.difference";
    case "*":
      return "calculator.op.product";
    case "/":
      return "calculator.op.quotient";
    case "%":
      return "calculator.op.modulo";
    case "^":
      return "calculator.op.power";
    default:
      return "calculator.op.expression";
  }
}

const EN_ONES = [
  "",
  "One",
  "Two",
  "Three",
  "Four",
  "Five",
  "Six",
  "Seven",
  "Eight",
  "Nine",
  "Ten",
  "Eleven",
  "Twelve",
  "Thirteen",
  "Fourteen",
  "Fifteen",
  "Sixteen",
  "Seventeen",
  "Eighteen",
  "Nineteen",
];
const EN_TENS = ["", "", "Twenty", "Thirty", "Forty", "Fifty", "Sixty", "Seventy", "Eighty", "Ninety"];
const EN_SCALES = ["", "Thousand", "Million", "Billion", "Trillion"];

function englishUnderThousand(value: number): string {
  const parts: string[] = [];
  const hundreds = Math.floor(value / 100);
  const remainder = value % 100;
  if (hundreds > 0) {
    parts.push(EN_ONES[hundreds], "Hundred");
  }
  if (remainder >= 20) {
    parts.push(EN_TENS[Math.floor(remainder / 10)]);
    if (remainder % 10 > 0) {
      parts.push(EN_ONES[remainder % 10]);
    }
  } else if (remainder > 0) {
    parts.push(EN_ONES[remainder]);
  }
  return parts.join(" ");
}

function integerToEnglishWords(value: number): string {
  if (value === 0) return "Zero";
  const prefix = value < 0 ? "Negative " : "";
  let remaining = Math.abs(value);
  const chunks: string[] = [];
  let scaleIndex = 0;
  while (remaining > 0) {
    const chunk = remaining % 1000;
    if (chunk > 0) {
      const label = englishUnderThousand(chunk);
      const scale = EN_SCALES[scaleIndex] ?? "";
      chunks.unshift(scale ? `${label} ${scale}` : label);
    }
    remaining = Math.floor(remaining / 1000);
    scaleIndex += 1;
  }
  return prefix + chunks.join(" ");
}

const ZH_DIGITS = ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"];
const ZH_SMALL_UNITS = ["", "十", "百", "千"];
const ZH_LARGE_UNITS = ["", "万", "亿", "兆"];

function chineseUnderTenThousand(value: number): string {
  let result = "";
  let pendingZero = false;
  let remaining = value;
  for (let unitIndex = 0; unitIndex < 4; unitIndex += 1) {
    const digit = remaining % 10;
    remaining = Math.floor(remaining / 10);
    if (digit === 0) {
      if (result) pendingZero = true;
    } else {
      const zeroChar = pendingZero ? "零" : "";
      result = `${ZH_DIGITS[digit]}${ZH_SMALL_UNITS[unitIndex]}${zeroChar}${result}`;
      pendingZero = false;
    }
  }
  return result;
}

function integerToChineseWords(value: number): string {
  if (value === 0) return "零";
  const prefix = value < 0 ? "负" : "";
  let remaining = Math.abs(value);
  const segments: Array<{ value: number; text: string; unit: string }> = [];
  let unitIndex = 0;
  while (remaining > 0) {
    const segment = remaining % 10000;
    if (segment > 0) {
      segments.push({
        value: segment,
        text: chineseUnderTenThousand(segment),
        unit: ZH_LARGE_UNITS[unitIndex] ?? "",
      });
    }
    remaining = Math.floor(remaining / 10000);
    unitIndex += 1;
  }
  segments.reverse();
  let output = "";
  for (let index = 0; index < segments.length; index += 1) {
    const current = segments[index];
    if (index > 0 && current.value < 1000) {
      output += "零";
    }
    output += current.text + current.unit;
  }
  return prefix + output.replace(/^一十/, "十");
}

export function numberToReadableWords(raw: string, locale: string): string | null {
  const cleaned = raw.trim();
  if (!/^-?\d+$/.test(cleaned)) return null;
  const parsed = Number(cleaned);
  if (!Number.isSafeInteger(parsed) || Math.abs(parsed) > 999_999_999_999) {
    return null;
  }
  return locale.toLowerCase().startsWith("zh")
    ? integerToChineseWords(parsed)
    : integerToEnglishWords(parsed);
}

export interface CalcQuickInsight {
  labelKey: "calculator.insight.hex" | "calculator.insight.bin" | "calculator.insight.percent";
  value: string;
}

export function getCalculatorInsights(rawAnswer: string, expression: string): CalcQuickInsight[] {
  const cleaned = rawAnswer.trim();
  const insights: CalcQuickInsight[] = [];
  if (/^-?\d+$/.test(cleaned)) {
    const parsed = Number(cleaned);
    if (Number.isSafeInteger(parsed) && parsed >= 0) {
      if (parsed >= 16 && parsed <= 0xffffffff) {
        insights.push({
          labelKey: "calculator.insight.hex",
          value: `0x${parsed.toString(16).toUpperCase()}`,
        });
      }
      if (parsed <= 255) {
        insights.push({
          labelKey: "calculator.insight.bin",
          value: `0b${parsed.toString(2)}`,
        });
      }
    }
  } else if (/^-?\d+\.\d+$/.test(cleaned)) {
    const parsed = Number(cleaned);
    const hasDivision = expression.includes("/");
    if (Number.isFinite(parsed) && hasDivision && Math.abs(parsed) > 0 && Math.abs(parsed) <= 10) {
      const percent = Number((parsed * 100).toFixed(2));
      insights.push({
        labelKey: "calculator.insight.percent",
        value: `${percent}%`,
      });
    }
  }
  return insights;
}

export function formatEquation(expression: string, rawAnswer: string): string {
  const formattedExpr = tokenizeExpression(expression)
    .map((token) => (token.isOperator ? ` ${token.text} ` : token.text))
    .join("")
    .replace(/\s+/g, " ")
    .trim();
  const formattedAnswer = formatCalculatorNumber(rawAnswer);
  return formattedExpr ? `${formattedExpr} = ${formattedAnswer}` : formattedAnswer;
}

export function looksLikeMathExpression(query: string): boolean {
  const compact = query.trim().replace(/\s+/g, "");
  if (!compact) return false;
  if (!/^[\d+\-*/%^().]+$/.test(compact)) return false;
  return /[+\-*/%^()]/.test(compact) && /\d/.test(compact);
}
