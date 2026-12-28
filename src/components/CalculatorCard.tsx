import { useEffect, useRef, useState } from "react";
import { ArrowRight, Check, Copy } from "lucide-react";
import {
  detectOperationKey,
  formatCalculatorNumber,
  getCalculatorInsights,
  numberToReadableWords,
  parseCalculatorAnswer,
  tokenizeExpression,
} from "../lib/calculatorDisplay";
import { useI18n } from "../i18n/i18n";
import type { SearchResult } from "../types";

interface CalculatorCardProps {
  result: SearchResult;
  index: number;
  total?: number;
  selected: boolean;
  onPointerMove: (index: number, clientX: number, clientY: number) => void;
  onRun: (result: SearchResult) => void;
  onCopyInsight?: (value: string) => void;
}

export function CalculatorCard({
  result,
  index, total,
  selected,
  onPointerMove,
  onRun,
  onCopyInsight,
}: CalculatorCardProps) {
  const { t, locale } = useI18n();
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
      }
    };
  }, []);

  const expression = result.subtitle?.trim() || "";
  const rawAnswer = parseCalculatorAnswer(result.title);
  const formattedAnswer = formatCalculatorNumber(rawAnswer);
  const expressionTokens = tokenizeExpression(expression);
  const opLabel = t(detectOperationKey(expression));
  const answerBadge = numberToReadableWords(rawAnswer, locale) ?? t("calculator.resultBadge");
  const insights = getCalculatorInsights(rawAnswer, expression);

  const handleCopyChip = (labelKey: string, value: string) => {
    onCopyInsight?.(value);
    setCopiedKey(labelKey);
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
    }
    timerRef.current = window.setTimeout(() => {
      setCopiedKey((current) => (current === labelKey ? null : current));
      timerRef.current = null;
    }, 1200);
  };

  return (
    <li
      role="option"
      aria-selected={selected}
      data-index={index}
      id={total ? `home-row-${index}` : undefined}
      aria-posinset={total ? index + 1 : undefined}
      aria-setsize={total}
      onMouseMove={(event) => onPointerMove(index, event.clientX, event.clientY)}
      onClick={() => onRun(result)}
      className={
        selected
          ? "flex cursor-pointer flex-col overflow-hidden rounded-[14px] border border-border-strong/80 bg-gradient-to-b from-sunken/65 to-sunken/95 transition-colors"
          : "flex cursor-pointer flex-col overflow-hidden rounded-[14px] border border-border/70 bg-gradient-to-b from-elevated/85 to-sunken/45 transition-colors hover:border-border-strong/70"
      }
    >
      <div
        className={`relative grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)] items-stretch ${
          insights.length > 0 ? "min-h-[108px] pt-2" : "min-h-[126px]"
        }`}
      >
        <div className="flex min-w-0 flex-col items-center justify-center gap-2 px-5 py-3 text-center">
          <div className="max-w-full truncate text-[26px] font-semibold leading-tight tracking-[-0.025em] tabular-nums text-foreground">
            {expressionTokens.map((token) => (
              <span
                key={token.id}
                className={token.isOperator ? "px-1 font-normal text-faint-foreground" : undefined}
              >
                {token.text}
              </span>
            ))}
          </div>
          <span className="max-w-full truncate rounded-full bg-elevated/75 px-3 py-0.5 text-[11px] font-medium text-muted-foreground">
            {opLabel}
          </span>
        </div>
        <div className="flex min-w-0 flex-col items-center justify-center gap-2 px-5 py-3 text-center">
          <div className="max-w-full truncate text-[30px] font-semibold leading-tight tracking-[-0.03em] tabular-nums text-foreground">
            {formattedAnswer}
          </div>
          <span className="max-w-full truncate rounded-full bg-elevated/75 px-3 py-0.5 text-[11px] font-medium text-muted-foreground">
            {answerBadge}
          </span>
        </div>
        <span
          aria-hidden="true"
          className="pointer-events-none absolute inset-y-4 left-1/2 w-px -translate-x-1/2 bg-gradient-to-b from-transparent via-border/90 to-transparent"
        />
        <span
          aria-hidden="true"
          className="pointer-events-none absolute top-1/2 left-1/2 inline-flex h-6 w-6 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full bg-sunken text-faint-foreground"
        >
          <ArrowRight size={13} strokeWidth={2} />
        </span>
      </div>
      {insights.length > 0 ? (
        <div className="flex flex-wrap items-center justify-center gap-1.5 px-4 pb-2.5 pt-0.5">
          {insights.map((insight) => {
            const isCopied = copiedKey === insight.labelKey;
            return (
              <button
                key={insight.labelKey}
                type="button"
                onClick={(event) => {
                  event.stopPropagation();
                  handleCopyChip(insight.labelKey, insight.value);
                }}
                className={
                  isCopied
                    ? "group/chip inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-success/12 px-2.5 py-0.5 text-[11px] tabular-nums transition-colors"
                    : "group/chip inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-foreground/[0.06] px-2.5 py-0.5 text-[11px] tabular-nums transition-colors hover:bg-foreground/[0.1] dark:bg-white/[0.08] dark:hover:bg-white/[0.14]"
                }
              >
                <span className="font-medium text-faint-foreground">{t(insight.labelKey)}</span>
                <span className={isCopied ? "font-semibold text-success" : "font-semibold text-foreground"}>
                  {insight.value}
                </span>
                {isCopied ? (
                  <Check size={10} strokeWidth={2.5} className="text-success" aria-hidden="true" />
                ) : (
                  <Copy
                    size={10}
                    className="text-faint-foreground opacity-0 transition-opacity group-hover/chip:opacity-100"
                    aria-hidden="true"
                  />
                )}
              </button>
            );
          })}
        </div>
      ) : null}
    </li>
  );
}
