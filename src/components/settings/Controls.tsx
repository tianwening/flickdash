import type { ReactNode } from "react";
import { ChevronDown, Plus, X } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import { Artwork, artOfBuiltin } from "../icons/Artwork";
import type { BuiltinIconName } from "../icons/BuiltinIcons";
import {
  SET_FOCUS_RING,
  SET_HIDE_ON_HOVER,
  SET_ICON,
  SET_ICON_GRADIENTS,
  SET_ICON_SIZES,
  SET_LABEL,
  SET_LABEL_SUB,
  SET_LABEL_TITLE,
  SET_ROW,
  SET_ROW_INDENT,
  SET_THUMB_BAR,
  SET_THUMB_BAR_FIRST,
  SET_THUMB_MINI,
  SET_THUMB_PIC,
  SET_THUMB_PIC_SELECTED,
  SET_THUMB_VARIANTS,
} from "./styles";

export type IconColorClass =
  | "mono"
  | "blue"
  | "orange"
  | "purple"
  | "pink"
  | "cyan"
  | "indigo"
  | "teal"
  | "yellow"
  | "green"
  | "gray";

interface SettingsSwitchProps {
  id?: string;
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  disabled?: boolean;
  ariaLabel?: string;
}

export function SettingsSwitch({
  id,
  checked,
  onCheckedChange,
  disabled = false,
  ariaLabel,
}: SettingsSwitchProps) {
  return (
    <button
      id={id}
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      disabled={disabled}
      className={[
        "relative h-[19px] w-8 shrink-0 cursor-pointer rounded-full border-0 p-0",
        "transition-colors duration-150 disabled:cursor-default disabled:opacity-50",
        SET_FOCUS_RING,
        checked ? "bg-primary" : "bg-border-strong",
        "after:absolute after:left-0.5 after:top-0.5 after:size-[15px] after:rounded-full",
        "after:bg-white after:shadow-[0_1px_2px_rgba(0,0,0,0.3)] after:transition-transform after:duration-150",
        checked ? "after:translate-x-[13px]" : "after:translate-x-0",
      ].join(" ")}
      onClick={() => onCheckedChange(!checked)}
    />
  );
}

interface SegmentedOption<T extends string> {
  value: T;
  label: string;
}

interface SegmentedControlProps<T extends string> {
  value: T;
  options: SegmentedOption<T>[];
  onChange: (value: T) => void;
  ariaLabel?: string;
}

export function SegmentedControl<T extends string>({
  value,
  options,
  onChange,
  ariaLabel,
}: SegmentedControlProps<T>) {
  return (
    <div
      className="inline-flex rounded-[7px] bg-sunken p-0.5"
      role="radiogroup"
      aria-label={ariaLabel}
    >
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          aria-checked={value === option.value}
          className={[
            "h-[22px] cursor-pointer rounded-[5px] border-0 bg-transparent px-2.5 text-[12px]",
            SET_FOCUS_RING,
            value === option.value
              ? "bg-elevated text-foreground shadow-[0_1px_2px_rgba(0,0,0,0.18)]"
              : "text-muted-foreground",
          ].join(" ")}
          onClick={() => onChange(option.value)}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

interface SettingsSelectProps<T extends string | number> {
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: string) => void;
  ariaLabel?: string;
  disabled?: boolean;
}

export function SettingsSelect<T extends string | number>({
  value,
  options,
  onChange,
  ariaLabel,
  disabled = false,
}: SettingsSelectProps<T>) {
  return (
    <span className="relative inline-flex items-center">
      <select
        className={`h-[26px] cursor-pointer appearance-none rounded-[6px] border-0 bg-transparent px-2.5 pr-6 text-[13px] text-foreground outline-none hover:bg-sunken focus-visible:bg-sunken ${SET_FOCUS_RING}`}
        aria-label={ariaLabel}
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(event.target.value)}
      >
        {options.map((option) => (
          <option key={String(option.value)} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
      <ChevronDown
        size={12}
        className="pointer-events-none absolute right-1.5 text-faint-foreground"
        aria-hidden="true"
      />
    </span>
  );
}

interface SettingsButtonProps {
  children: ReactNode;
  onClick?: () => void;
  variant?: "default" | "danger" | "primary" | "ghost";
  disabled?: boolean;
  type?: "button" | "submit";
  title?: string;
}

export function SettingsButton({
  children,
  onClick,
  variant = "default",
  disabled = false,
  type = "button",
  title,
}: SettingsButtonProps) {
  const cls =
    variant === "danger"
      ? "bg-sunken text-destructive hover:not-disabled:bg-border"
      : variant === "primary"
        ? "bg-primary text-primary-foreground hover:not-disabled:opacity-90"
        : variant === "ghost"
          ? "bg-transparent text-muted-foreground hover:not-disabled:bg-sunken hover:not-disabled:text-foreground"
          : "bg-sunken text-foreground hover:not-disabled:bg-border";
  return (
    <button
      type={type}
      className={[
        "inline-flex h-[26px] cursor-pointer items-center justify-center gap-1.5",
        "whitespace-nowrap rounded-[6px] border-0 px-3 text-[12.5px]",
        "transition-colors disabled:cursor-default disabled:opacity-50",
        SET_FOCUS_RING,
        cls,
      ].join(" ")}
      disabled={disabled}
      title={title}
      onClick={onClick}
    >
      {children}
    </button>
  );
}

interface SettingsIconButtonProps {
  children: ReactNode;
  onClick?: () => void;
  ghost?: boolean;
  disabled?: boolean;
  title?: string;
  ariaLabel?: string;
  className?: string;
}

export function SettingsIconButton({
  children,
  onClick,
  ghost = false,
  disabled = false,
  title,
  ariaLabel,
  className = "",
}: SettingsIconButtonProps) {
  return (
    <button
      type="button"
      className={[
        "inline-grid size-[26px] shrink-0 cursor-pointer place-items-center rounded-[6px]",
        "border-0 p-0 text-muted-foreground hover:not-disabled:text-foreground",
        "transition-colors disabled:cursor-default disabled:opacity-50",
        SET_FOCUS_RING,
        ghost ? "bg-transparent hover:not-disabled:bg-sunken" : "bg-sunken hover:not-disabled:bg-border",
        className,
      ]
        .filter(Boolean)
        .join(" ")}
      disabled={disabled}
      title={title}
      aria-label={ariaLabel ?? title}
      onClick={onClick}
    >
      {children}
    </button>
  );
}

export function SettingsCard({ children }: { children: ReactNode }) {
  return (
    <div className="overflow-hidden rounded-[10px] border border-border/80 bg-elevated [&+&]:mt-3">
      {children}
    </div>
  );
}

export function SettingsGroupTitle({ children }: { children?: ReactNode }) {
  return (
    <div className="mb-2 mt-6 min-h-px px-1 text-[13px] font-semibold text-foreground first:mt-1.5">
      {children}
    </div>
  );
}

export function SettingsFootnote({ children }: { children: ReactNode }) {
  return <div className="mt-2 px-1 text-[11.5px] leading-[1.5] text-faint-foreground">{children}</div>;
}

interface SettingsRowCProps {
  label: ReactNode;
  sub?: ReactNode;
  children?: ReactNode;
  tall?: boolean;
  indent?: boolean;
  clickable?: boolean;
  onClick?: () => void;
  leading?: ReactNode;
}

export function SettingsRowC({
  label,
  sub,
  children,
  tall = false,
  indent = false,
  clickable = false,
  onClick,
  leading,
}: SettingsRowCProps) {
  const classes = [
    SET_ROW,
    tall ? "items-start pb-3.5 pt-3" : "",
    indent ? SET_ROW_INDENT : "",
    clickable
      ? `cursor-pointer transition-colors hover:bg-sunken/50 ${SET_FOCUS_RING} focus-visible:ring-inset`
      : "",
  ]
    .filter(Boolean)
    .join(" ");
  return (
    <div
      className={classes}
      role={clickable ? "button" : undefined}
      tabIndex={clickable ? 0 : undefined}
      onClick={onClick}
      onKeyDown={
        clickable && onClick
          ? (event) => {
              if (event.target !== event.currentTarget) return;
              if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                onClick();
              }
            }
          : undefined
      }
    >
      {leading}
      <div className={SET_LABEL}>
        <span className={SET_LABEL_TITLE}>{label}</span>
        {sub ? <span className={SET_LABEL_SUB}>{sub}</span> : null}
      </div>
      {children}
    </div>
  );
}

export function SettingsIconTile({
  color,
  size = "sm",
  children,
}: {
  color: IconColorClass;
  size?: "sm" | "md" | "lg";
  children: ReactNode;
}) {
  return (
    <span
      className={[
        SET_ICON,
        SET_ICON_SIZES[size] ?? SET_ICON_SIZES.sm,
        SET_ICON_GRADIENTS[color] ?? "",
      ]
        .filter(Boolean)
        .join(" ")}
    >
      {children}
    </span>
  );
}

export function SettingsHeroCard({
  icon,
  title,
  description,
  meta,
  trailing,
}: {
  icon: ReactNode;
  title: string;
  description: string;
  meta?: ReactNode;
  trailing?: ReactNode;
}) {
  return (
    <SettingsCard>
      <div className="flex items-center gap-3.5 p-4">
        {icon}
        <div className={SET_LABEL}>
          <b className="block text-[15px] font-semibold text-foreground">{title}</b>
          <small className="mt-0.5 block text-[12px] text-muted-foreground">{description}</small>
          {meta ? (
            <div className="mt-1 flex gap-1.5 text-[11.5px] text-faint-foreground">{meta}</div>
          ) : null}
        </div>
        {trailing}
      </div>
    </SettingsCard>
  );
}

/**
 * The artwork of a built-in page, drawn like an application icon.
 *
 * The settings pages are the products of Flickdash itself, so they carry the
 * same artwork the launcher shows instead of a bare glyph in a soft tile.
 */
export function SettingsArtTile({
  name,
  size = 28,
}: {
  name: BuiltinIconName;
  size?: number;
}) {
  return <Artwork name={artOfBuiltin(name)} size={size} />;
}

export function SettingsAddRow({
  label,
  onClick,
  disabled = false,
}: {
  label: string;
  onClick: () => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      disabled={disabled}
      className={[
        SET_ROW,
        SET_ROW_INDENT,
        "w-full cursor-pointer border-0 bg-transparent text-left text-primary transition-colors hover:bg-sunken/50 disabled:cursor-not-allowed disabled:opacity-50",
        `${SET_FOCUS_RING} focus-visible:ring-inset`,
      ].join(" ")}
      onClick={onClick}
    >
      <span className="inline-grid size-6 shrink-0 place-items-center rounded-[6px] text-primary">
        <Plus size={14} aria-hidden="true" />
      </span>
      <div className={SET_LABEL}>{label}</div>
    </button>
  );
}

export function SettingsRemovableRow({
  leading,
  label,
  sub,
  removeLabel,
  onRemove,
}: {
  leading: ReactNode;
  label: string;
  sub?: string;
  removeLabel: string;
  onRemove: () => void;
}) {
  return (
    <div className={[SET_ROW, SET_ROW_INDENT].join(" ")}>
      {leading}
      <div className={SET_LABEL}>
        <span className={SET_LABEL_TITLE}>{label}</span>
        {sub ? <span className={SET_LABEL_SUB}>{sub}</span> : null}
      </div>
      <SettingsIconButton
        ghost
        className={SET_HIDE_ON_HOVER}
        ariaLabel={removeLabel}
        title={removeLabel}
        onClick={onRemove}
      >
        <X size={13} aria-hidden="true" />
      </SettingsIconButton>
    </div>
  );
}

export function ThumbOption({
  selected,
  label,
  picClass,
  onClick,
}: {
  selected: boolean;
  label: string;
  picClass: "auto" | "light" | "dark" | "glass" | "solid";
  onClick: () => void;
}) {
  const variant = SET_THUMB_VARIANTS[picClass] ?? SET_THUMB_VARIANTS.auto;
  return (
    <button
      type="button"
      className={[
        "flex cursor-pointer flex-col items-center gap-1.5 rounded-[10px] border-0 bg-transparent p-1 text-[12px]",
        SET_FOCUS_RING,
        selected ? "text-foreground" : "text-muted-foreground",
      ].join(" ")}
      aria-pressed={selected}
      onClick={onClick}
    >
      <span
        className={[
          SET_THUMB_PIC,
          variant.pic,
          selected ? SET_THUMB_PIC_SELECTED : "",
        ]
          .filter(Boolean)
          .join(" ")}
      >
        <span className={[SET_THUMB_MINI, variant.mini].join(" ")}>
          <i className={[SET_THUMB_BAR, SET_THUMB_BAR_FIRST, variant.bar].join(" ")} />
          <i className={[SET_THUMB_BAR, variant.bar].join(" ")} />
          <i className={[SET_THUMB_BAR, variant.bar].join(" ")} />
          <i className={[SET_THUMB_BAR, variant.bar].join(" ")} style={{ width: "70%" }} />
        </span>
      </span>
      <span>{label}</span>
    </button>
  );
}

interface HistorySwitchProps {
  enabled: boolean;
  onChange: (enabled: boolean) => void;
}

export function HistorySwitch({ enabled, onChange }: HistorySwitchProps) {
  return <SettingsSwitch checked={enabled} onCheckedChange={onChange} />;
}

interface EditorButtonsProps {
  editing: boolean;
  saving: boolean;
  onSave: () => void;
  onCancel: () => void;
}

export function EditorButtons({ editing, saving, onSave, onCancel }: EditorButtonsProps) {
  const { t } = useI18n();
  return (
    <>
      <SettingsButton type="button" variant="primary" onClick={() => onSave()} disabled={saving}>
        {editing ? t("common.save") : t("common.add")}
      </SettingsButton>
      {editing ? (
        <SettingsButton type="button" variant="default" onClick={() => onCancel()}>
          {t("common.cancel")}
        </SettingsButton>
      ) : null}
    </>
  );
}

interface EntryActionsProps {
  onEdit: () => void;
  onRemove: () => void;
}

export function EntryActions({ onEdit, onRemove }: EntryActionsProps) {
  const { t } = useI18n();
  return (
    <span className="inline-flex items-center gap-1">
      <SettingsButton type="button" variant="ghost" onClick={() => onEdit()}>
        {t("common.edit")}
      </SettingsButton>
      <SettingsButton type="button" variant="ghost" onClick={() => onRemove()}>
        {t("common.delete")}
      </SettingsButton>
    </span>
  );
}
