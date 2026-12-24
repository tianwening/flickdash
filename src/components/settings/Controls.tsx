import type { ReactNode } from "react";
import { ChevronDown, Plus, X } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import { Button } from "../ui/button";

export type IconColorClass =
  | "mono"
  | "sc-c-blue"
  | "sc-c-orange"
  | "sc-c-purple"
  | "sc-c-pink"
  | "sc-c-cyan"
  | "sc-c-indigo"
  | "sc-c-teal"
  | "sc-c-yellow"
  | "sc-c-green"
  | "sc-c-gray";

interface SettingsSwitchProps {
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
  disabled?: boolean;
  ariaLabel?: string;
}

export function SettingsSwitch({
  checked,
  onCheckedChange,
  disabled = false,
  ariaLabel,
}: SettingsSwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      disabled={disabled}
      className={`sc-switch${checked ? " on" : ""}`}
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
    <div className="sc-seg" role="radiogroup" aria-label={ariaLabel}>
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          aria-checked={value === option.value}
          className={value === option.value ? "on" : undefined}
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
    <span className="sc-select-wrap">
      <select
        className="sc-select"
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
      <ChevronDown size={12} className="sc-select-chev" aria-hidden="true" />
    </span>
  );
}

interface SettingsButtonProps {
  children: ReactNode;
  onClick?: () => void;
  variant?: "default" | "danger" | "primary";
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
      ? "sc-btn danger"
      : variant === "primary"
        ? "sc-btn primary"
        : "sc-btn";
  return (
    <button
      type={type}
      className={cls}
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
      className={`sc-icon-btn${ghost ? " ghost" : ""}${className ? ` ${className}` : ""}`}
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
  return <div className="sc-card">{children}</div>;
}

export function SettingsGroupTitle({ children }: { children?: ReactNode }) {
  return <div className="sc-group-title">{children}</div>;
}

export function SettingsFootnote({ children }: { children: ReactNode }) {
  return <div className="sc-foot">{children}</div>;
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
    "sc-row",
    tall ? "tall" : "",
    indent ? "indent" : "",
    clickable ? "click" : "",
  ]
    .filter(Boolean)
    .join(" ");
  return (
    <div className={classes} onClick={onClick}>
      {leading}
      <div className="sc-lbl">
        <b>{label}</b>
        {sub ? <small>{sub}</small> : null}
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
  const sizeCls = size === "lg" ? " lg" : size === "md" ? " md" : "";
  return <span className={`sc-ico ${color}${sizeCls}`}>{children}</span>;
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
      <div className="sc-hero">
        {icon}
        <div className="sc-lbl">
          <b>{title}</b>
          <small>{description}</small>
          {meta ? <div className="sc-meta">{meta}</div> : null}
        </div>
        {trailing}
      </div>
    </SettingsCard>
  );
}

export function SettingsAddRow({
  label,
  onClick,
}: {
  label: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      className="sc-row click indent w-full border-0 bg-transparent text-left"
      style={{ color: "var(--sc-accent)" }}
      onClick={onClick}
    >
      <span
        className="sc-ico md"
        style={{ background: "transparent", boxShadow: "none", color: "var(--sc-accent)" }}
      >
        <Plus size={14} aria-hidden="true" />
      </span>
      <div className="sc-lbl">{label}</div>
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
    <div className="sc-row indent">
      {leading}
      <div className="sc-lbl">
        <b>{label}</b>
        {sub ? <small>{sub}</small> : null}
      </div>
      <SettingsIconButton
        ghost
        className="sc-hide-hover"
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
  return (
    <button
      type="button"
      className={`sc-thumb${selected ? " on" : ""}`}
      aria-pressed={selected}
      onClick={onClick}
    >
      <span className={`sc-pic ${picClass}`}>
        <span className="sc-mini">
          <i />
          <i />
          <i />
          <i style={{ width: "70%" }} />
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
      <Button type="button" variant="default" size="sm" onClick={() => onSave()} disabled={saving}>
        {editing ? t("common.save") : t("common.add")}
      </Button>
      {editing ? (
        <Button type="button" variant="secondary" size="sm" onClick={() => onCancel()}>
          {t("common.cancel")}
        </Button>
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
      <Button type="button" variant="ghost" size="xs" onClick={() => onEdit()}>
        {t("common.edit")}
      </Button>
      <Button type="button" variant="ghost" size="xs" onClick={() => onRemove()}>
        {t("common.delete")}
      </Button>
    </span>
  );
}
