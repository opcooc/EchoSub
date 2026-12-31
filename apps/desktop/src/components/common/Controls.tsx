import {
  Button,
  Checkbox,
  ColorField,
  ColorSwatch,
  Description,
  FieldError,
  Input,
  InputGroup,
  Label,
  ListBox,
  NumberField,
  Radio,
  RadioGroup,
  Select,
  Slider,
  Switch,
  TextArea,
  TextField,
  parseColor,
} from "@heroui/react";
import { Eye, EyeOff } from "lucide-react";
import type { ReactNode } from "react";
import { useMemo, useState } from "react";

function cx(...parts: Array<string | false | null | undefined>): string {
  return parts.filter(Boolean).join(" ");
}

/** True when a caller set a base (non-responsive) width such as `w-52` or `w-full sm:w-72`. */
function hasExplicitWidth(className?: string): boolean {
  return Boolean(className && /(?:^|\s)w-/.test(className));
}

/** Root width class for form fields: caller width wins over the default w-full. */
function fieldRootClass(fullWidth: boolean, className?: string): string {
  if (hasExplicitWidth(className)) return className ?? "";
  return cx(fullWidth ? "w-full" : "w-auto", className);
}

/**
 * Radio / checkbox control edge. HeroUI draws the unselected edge from `--field-border`,
 * which reads as nearly invisible at 1px on a 16px control.
 * Orca draws the same choice edge from a stronger muted-foreground token, so we apply
 * `border-muted` on the unselected control and darken it to `foreground` on row hover.
 * Selected controls keep HeroUI's accent fill and transparent edge.
 * Class strings are static so Tailwind can generate them.
 */
export function choiceControlClass(selected: boolean): string {
  return selected ? "border-transparent" : "border-muted group-hover:border-foreground";
}

const FIELD_LABEL_CLASS = "text-body leading-detail font-medium";
const FIELD_DESCRIPTION_CLASS = "text-xs leading-detail";
const FIELD_TEXT_CLASS = "text-body";

export interface SelectOption {
  id: string;
  label: string;
  description?: string;
  disabled?: boolean;
}

export interface SelectFieldProps {
  label?: string;
  ariaLabel?: string;
  hideLabel?: boolean;
  value: string | null;
  onChange: (value: string) => void;
  options: SelectOption[];
  placeholder?: string;
  className?: string;
  isDisabled?: boolean;
  fullWidth?: boolean;
  variant?: "primary" | "secondary";
  description?: string;
}

/** HeroUI v3 Select composed with Label / Trigger / Popover / ListBox. */
export function SelectField({
  label,
  ariaLabel,
  hideLabel,
  value,
  onChange,
  options,
  placeholder,
  className,
  isDisabled,
  fullWidth = true,
  variant = "primary",
  description,
}: SelectFieldProps) {
  const hasLabel = Boolean(label) && !hideLabel;
  const resolvedFullWidth = fullWidth && !hasExplicitWidth(className);
  return (
    <Select
      className={fieldRootClass(fullWidth, className)}
      aria-label={hasLabel ? undefined : ariaLabel ?? label ?? placeholder ?? "select"}
      value={value && value.length > 0 ? value : null}
      onChange={(key) => {
        if (key === null || key === undefined) return;
        onChange(String(Array.isArray(key) ? key[0] : key));
      }}
      placeholder={placeholder ?? label ?? "—"}
      isDisabled={isDisabled}
      fullWidth={resolvedFullWidth}
      variant={variant}
    >
      {hasLabel ? <Label className={FIELD_LABEL_CLASS}>{label}</Label> : null}
      <Select.Trigger
        aria-label={hideLabel ? ariaLabel ?? label ?? "select" : ariaLabel}
        className="h-9 min-h-9 py-0 text-body whitespace-nowrap"
      >
        <Select.Value className={FIELD_TEXT_CLASS}>
          {({ isPlaceholder, selectedText }) => (
            <span
              className={cx(
                "block min-w-0 flex-1 truncate whitespace-nowrap",
                (isPlaceholder || !selectedText) && "text-field-placeholder",
              )}
              title={isPlaceholder || !selectedText ? undefined : selectedText}
            >
              {isPlaceholder || !selectedText ? placeholder ?? label ?? "—" : selectedText}
            </span>
          )}
        </Select.Value>
        <Select.Indicator />
      </Select.Trigger>
      {description ? (
        <Description className={FIELD_DESCRIPTION_CLASS}>{description}</Description>
      ) : null}
      <Select.Popover>
        <ListBox>
          {options.map((option) => (
            <ListBox.Item
              key={option.id}
              id={option.id}
              textValue={option.label}
              isDisabled={option.disabled}
            >
              {option.description ? (
                <div className="flex min-w-0 flex-col">
                  <span>{option.label}</span>
                  <span className="text-xs text-muted">{option.description}</span>
                </div>
              ) : (
                option.label
              )}
              <ListBox.ItemIndicator />
            </ListBox.Item>
          ))}
        </ListBox>
      </Select.Popover>
    </Select>
  );
}

export interface SwitchFieldProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label?: ReactNode;
  ariaLabel?: string;
  isDisabled?: boolean;
  size?: "sm" | "md" | "lg";
}

/** Label-less switch (for settings rows) or inline switch with visible label. */
export function SwitchField({ checked, onChange, label, ariaLabel, isDisabled, size }: SwitchFieldProps) {
  return (
    <Switch
      isSelected={checked}
      onChange={onChange}
      isDisabled={isDisabled}
      size={size}
      className="shrink-0"
      aria-label={label ? undefined : ariaLabel ?? "toggle"}
    >
      <Switch.Content className="gap-2">
        <Switch.Control>
          <Switch.Thumb />
        </Switch.Control>
        {label ? <span className="text-body leading-detail font-medium">{label}</span> : null}
      </Switch.Content>
    </Switch>
  );
}

export interface CheckboxFieldProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  children?: ReactNode;
  ariaLabel?: string;
  isDisabled?: boolean;
  isIndeterminate?: boolean;
  className?: string;
  variant?: "primary" | "secondary";
}

export function CheckboxField({
  checked,
  onChange,
  children,
  ariaLabel,
  isDisabled,
  isIndeterminate,
  className,
  variant,
}: CheckboxFieldProps) {
  const selected = checked || Boolean(isIndeterminate);
  return (
    <Checkbox
      isSelected={checked}
      onChange={onChange}
      isDisabled={isDisabled}
      isIndeterminate={isIndeterminate}
      aria-label={children ? undefined : ariaLabel}
      className={className}
      variant={variant}
    >
      <Checkbox.Content className="group gap-2 text-body leading-detail font-medium">
        <Checkbox.Control className={cx("size-4 shrink-0", choiceControlClass(selected))}>
          <Checkbox.Indicator />
        </Checkbox.Control>
        {children}
      </Checkbox.Content>
    </Checkbox>
  );
}

export interface SliderFieldProps {
  label?: string;
  ariaLabel?: string;
  hideLabel?: boolean;
  value: number;
  onChange: (value: number) => void;
  minValue: number;
  maxValue: number;
  step?: number;
  formatValue?: (value: number) => string;
  className?: string;
  isDisabled?: boolean;
}

export function SliderField({
  label,
  ariaLabel,
  hideLabel,
  value,
  onChange,
  minValue,
  maxValue,
  step = 1,
  formatValue,
  className,
  isDisabled,
}: SliderFieldProps) {
  return (
    <Slider
      className={cx("w-full", className)}
      value={value}
      onChange={(next) => {
        if (typeof next === "number") onChange(next);
      }}
      minValue={minValue}
      maxValue={maxValue}
      step={step}
      isDisabled={isDisabled}
      aria-label={hideLabel ? ariaLabel ?? label ?? "slider" : ariaLabel}
    >
      {label && !hideLabel ? <Label className={FIELD_LABEL_CLASS}>{label}</Label> : null}
      <Slider.Output className="text-body font-medium tabular-nums">
        {() => (formatValue ? formatValue(value) : String(value))}
      </Slider.Output>
      <Slider.Track>
        <Slider.Fill />
        <Slider.Thumb />
      </Slider.Track>
    </Slider>
  );
}

export interface RadioOption {
  value: string;
  label: string;
  description?: string;
  disabled?: boolean;
}

export interface RadioGroupFieldProps {
  label?: string;
  hideLabel?: boolean;
  ariaLabel?: string;
  value: string;
  onChange: (value: string) => void;
  options: RadioOption[];
  orientation?: "horizontal" | "vertical";
  className?: string;
  isDisabled?: boolean;
  variant?: "primary" | "secondary";
}

export function RadioGroupField({
  label,
  hideLabel,
  ariaLabel,
  value,
  onChange,
  options,
  orientation = "vertical",
  className,
  isDisabled,
  variant,
}: RadioGroupFieldProps) {
  return (
    <RadioGroup
      value={value}
      onChange={onChange}
      orientation={orientation}
      className={cx(
        "[&_[data-slot=radio]]:mt-0",
        orientation === "horizontal" ? "gap-x-4 gap-y-2" : "gap-2",
        className,
      )}
      isDisabled={isDisabled}
      variant={variant}
      aria-label={!label || hideLabel ? ariaLabel ?? label ?? "radio group" : undefined}
    >
      {label && !hideLabel ? <Label className={FIELD_LABEL_CLASS}>{label}</Label> : null}
      {options.map((option) => {
        const selected = option.value === value;
        return (
          <Radio key={option.value} value={option.value} isDisabled={option.disabled}>
            <Radio.Content className="group gap-2 text-body leading-detail font-medium">
              <Radio.Control className={cx("size-4 shrink-0 rounded-full", choiceControlClass(selected))}>
                <Radio.Indicator />
              </Radio.Control>
              {option.label}
            </Radio.Content>
            {option.description ? (
              <Description className={cx("ps-6", FIELD_DESCRIPTION_CLASS)}>
                {option.description}
              </Description>
            ) : null}
          </Radio>
        );
      })}
    </RadioGroup>
  );
}

export interface TextInputFieldProps {
  label?: string;
  hideLabel?: boolean;
  ariaLabel?: string;
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  type?: string;
  prefix?: ReactNode;
  suffix?: ReactNode;
  description?: string;
  errorMessage?: string;
  isInvalid?: boolean;
  isDisabled?: boolean;
  className?: string;
  fullWidth?: boolean;
  variant?: "primary" | "secondary";
  autoComplete?: string;
  inputMode?: "text" | "numeric" | "decimal" | "url" | "email" | "search";
  onBlur?: () => void;
}

export function TextInputField({
  label,
  hideLabel,
  ariaLabel,
  value,
  onChange,
  placeholder,
  type = "text",
  prefix,
  suffix,
  description,
  errorMessage,
  isInvalid,
  isDisabled,
  className,
  fullWidth = true,
  variant,
  autoComplete,
  inputMode,
  onBlur,
}: TextInputFieldProps) {
  const hasLabel = Boolean(label) && !hideLabel;
  const labelText = ariaLabel ?? label ?? placeholder ?? "input";
  const resolvedFullWidth = fullWidth && !hasExplicitWidth(className);
  return (
    <TextField
      className={fieldRootClass(fullWidth, className)}
      value={value}
      onChange={onChange}
      isDisabled={isDisabled}
      isInvalid={isInvalid || Boolean(errorMessage)}
      fullWidth={resolvedFullWidth}
      aria-label={hasLabel ? undefined : labelText}
      autoComplete={autoComplete}
    >
      {hasLabel ? <Label className={FIELD_LABEL_CLASS}>{label}</Label> : null}
      {prefix || suffix ? (
        <InputGroup className="w-full" variant={variant}>
          {prefix ? <InputGroup.Prefix>{prefix}</InputGroup.Prefix> : null}
          <InputGroup.Input
            type={type}
            placeholder={placeholder}
            aria-label={hasLabel ? undefined : labelText}
            inputMode={inputMode}
            autoComplete={autoComplete}
            onBlur={onBlur}
            className="h-9 py-0 text-body"
          />
          {suffix ? <InputGroup.Suffix>{suffix}</InputGroup.Suffix> : null}
        </InputGroup>
      ) : (
        <Input
          type={type}
          placeholder={placeholder}
          variant={variant}
          aria-label={hasLabel ? undefined : labelText}
          inputMode={inputMode}
          autoComplete={autoComplete}
          onBlur={onBlur}
          className="h-9 py-0 text-body"
        />
      )}
      {description ? (
        <Description className={FIELD_DESCRIPTION_CLASS}>{description}</Description>
      ) : null}
      {errorMessage ? <FieldError>{errorMessage}</FieldError> : null}
    </TextField>
  );
}

export interface TextAreaFieldProps {
  label?: string;
  hideLabel?: boolean;
  ariaLabel?: string;
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  rows?: number;
  description?: string;
  isDisabled?: boolean;
  isInvalid?: boolean;
  errorMessage?: string;
  className?: string;
}

export function TextAreaField({
  label,
  hideLabel,
  ariaLabel,
  value,
  onChange,
  placeholder,
  rows = 4,
  description,
  isDisabled,
  isInvalid,
  errorMessage,
  className,
}: TextAreaFieldProps) {
  const hasLabel = Boolean(label) && !hideLabel;
  const labelText = ariaLabel ?? label ?? placeholder ?? "text";
  return (
    <TextField
      className={cx("w-full", className)}
      value={value}
      onChange={onChange}
      isDisabled={isDisabled}
      isInvalid={isInvalid || Boolean(errorMessage)}
      fullWidth
      aria-label={hasLabel ? undefined : labelText}
    >
      {hasLabel ? <Label className={FIELD_LABEL_CLASS}>{label}</Label> : null}
      <TextArea
        placeholder={placeholder}
        rows={rows}
        aria-label={hasLabel ? undefined : labelText}
        className={FIELD_TEXT_CLASS}
      />
      {description ? (
        <Description className={FIELD_DESCRIPTION_CLASS}>{description}</Description>
      ) : null}
      {errorMessage ? <FieldError>{errorMessage}</FieldError> : null}
    </TextField>
  );
}

export interface PasswordInputFieldProps {
  label?: string;
  hideLabel?: boolean;
  ariaLabel?: string;
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  description?: string;
  isDisabled?: boolean;
  className?: string;
  showLabel: string;
  hideLabelText: string;
  onToggleShow: (visible: boolean) => void;
  show?: boolean;
  onBlur?: () => void;
}

export function PasswordInputField({
  label,
  hideLabel,
  ariaLabel,
  value,
  onChange,
  placeholder,
  description,
  isDisabled,
  className,
  showLabel,
  hideLabelText,
  show,
  onToggleShow,
  onBlur,
}: PasswordInputFieldProps) {
  const [internalShow, setInternalShow] = useState(false);
  const visible = show ?? internalShow;
  const toggle = () => {
    const next = !visible;
    if (show === undefined) setInternalShow(next);
    onToggleShow(next);
  };
  return (
    <TextInputField
      label={label}
      hideLabel={hideLabel}
      ariaLabel={ariaLabel}
      value={value}
      onChange={onChange}
      placeholder={placeholder}
      description={description}
      isDisabled={isDisabled}
      className={className}
      type={visible ? "text" : "password"}
      autoComplete="off"
      onBlur={onBlur}
      suffix={
        <Button
          isIconOnly
          size="sm"
          variant="ghost"
          aria-label={visible ? hideLabelText : showLabel}
          onPress={toggle}
        >
          {visible ? <EyeOff className="size-4" /> : <Eye className="size-4" />}
        </Button>
      }
    />
  );
}

export interface NumberInputFieldProps {
  label?: string;
  hideLabel?: boolean;
  ariaLabel?: string;
  value: number;
  onChange: (value: number) => void;
  minValue?: number;
  maxValue?: number;
  step?: number;
  className?: string;
  isDisabled?: boolean;
  formatOptions?: Intl.NumberFormatOptions;
}

export function NumberInputField({
  label,
  hideLabel,
  ariaLabel,
  value,
  onChange,
  minValue,
  maxValue,
  step,
  className,
  isDisabled,
  formatOptions,
}: NumberInputFieldProps) {
  const labelText = ariaLabel ?? label ?? "number";
  return (
    <NumberField
      className={cx("w-full", className)}
      value={value}
      onChange={(next) => {
        if (typeof next === "number" && Number.isFinite(next)) onChange(next);
      }}
      minValue={minValue}
      maxValue={maxValue}
      step={step}
      isDisabled={isDisabled}
      formatOptions={formatOptions}
      aria-label={label && !hideLabel ? undefined : labelText}
    >
      {label && !hideLabel ? <Label className={FIELD_LABEL_CLASS}>{label}</Label> : null}
      <NumberField.Group>
        <NumberField.DecrementButton aria-label="Decrease" />
        <NumberField.Input aria-label={labelText} className="text-body" />
        <NumberField.IncrementButton aria-label="Increase" />
      </NumberField.Group>
    </NumberField>
  );
}

export interface ColorInputFieldProps {
  label?: string;
  ariaLabel?: string;
  value: string;
  onChange: (hex: string) => void;
  className?: string;
  isDisabled?: boolean;
}

/** HeroUI ColorField controlled by hex string; colors are subtitle appearance data. */
export function ColorInputField({
  label,
  ariaLabel,
  value,
  onChange,
  className,
  isDisabled,
}: ColorInputFieldProps) {
  const color = useMemo(() => {
    try {
      return parseColor(value);
    } catch {
      return null;
    }
  }, [value]);
  return (
    <ColorField
      className={cx("w-[168px]", className)}
      value={color}
      onChange={(next) => {
        if (next) onChange(next.toString("hex"));
      }}
      isDisabled={isDisabled}
      aria-label={ariaLabel ?? label ?? "color"}
    >
      <ColorField.Group>
        <ColorField.Prefix>
          <ColorSwatch color={color ?? undefined} size="xs" />
        </ColorField.Prefix>
        <ColorField.Input aria-label={ariaLabel ?? label ?? "color"} />
      </ColorField.Group>
    </ColorField>
  );
}
