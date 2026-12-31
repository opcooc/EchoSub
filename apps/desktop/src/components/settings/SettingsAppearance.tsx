import {
  Button,
  ColorSwatchPicker,
  Radio,
  RadioGroup,
  Tooltip,
} from "@heroui/react";
import {
  AlignCenter,
  AlignLeft,
  AlignRight,
  Monitor,
  Moon,
  RotateCcw,
  Sun,
  Upload,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  choiceControlClass,
  ColorInputField,
  SelectField,
  SliderField,
  SwitchField,
} from "@/components/common/Controls";
import { ConfirmDialog } from "@/components/subtitle/ConfirmDialog";
import {
  SUBTITLE_BG_COLOR_PRESETS,
  SUBTITLE_COLOR_PRESETS,
  SUBTITLE_FONT_OPTIONS,
  SUBTITLE_FONT_WEIGHT_OPTIONS,
} from "@/lib/appearanceDefaults";
import { useI18n } from "@/lib/i18n";
import { notifyInfo, notifySuccess } from "@/lib/notify";
import { applyTextAppearance, buildSubtitleCardStyle } from "@/lib/subtitleStyle";
import { useSettingsStore } from "@/stores/settings";
import type { AppearanceTheme, TextAlignOption } from "@/lib/types";
import { RowDivider, SettingRow, SettingsCard, SettingsSection } from "./SettingRow";

const FONTS_KEY = "echosub.fonts";

type PositionKey =
  | "top-left"
  | "top-center"
  | "top-right"
  | "middle-left"
  | "middle-center"
  | "middle-right"
  | "bottom-left"
  | "bottom-center"
  | "bottom-right";

type PositionLabelKey =
  | "posTopLeft"
  | "posTopCenter"
  | "posTopRight"
  | "posMiddleLeft"
  | "posMiddleCenter"
  | "posMiddleRight"
  | "posBottomLeft"
  | "posBottomCenter"
  | "posBottomRight";

const POSITIONS: Array<{ key: PositionKey; labelKey: PositionLabelKey; v: "start" | "center" | "end"; h: "start" | "center" | "end" }> = [
  { key: "top-left", labelKey: "posTopLeft", v: "start", h: "start" },
  { key: "top-center", labelKey: "posTopCenter", v: "start", h: "center" },
  { key: "top-right", labelKey: "posTopRight", v: "start", h: "end" },
  { key: "middle-left", labelKey: "posMiddleLeft", v: "center", h: "start" },
  { key: "middle-center", labelKey: "posMiddleCenter", v: "center", h: "center" },
  { key: "middle-right", labelKey: "posMiddleRight", v: "center", h: "end" },
  { key: "bottom-left", labelKey: "posBottomLeft", v: "end", h: "start" },
  { key: "bottom-center", labelKey: "posBottomCenter", v: "end", h: "center" },
  { key: "bottom-right", labelKey: "posBottomRight", v: "end", h: "end" },
];

function positionAlignment(position: string): { v: "start" | "center" | "end"; h: "start" | "center" | "end" } {
  const found = POSITIONS.find((p) => p.key === position);
  return found ?? { v: "end", h: "center" };
}

function loadStoredFonts(): string[] {
  try {
    const raw = localStorage.getItem(FONTS_KEY);
    const parsed = raw ? (JSON.parse(raw) as unknown) : null;
    return Array.isArray(parsed) ? parsed.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

function saveStoredFonts(fonts: string[]): void {
  try {
    localStorage.setItem(FONTS_KEY, JSON.stringify(fonts));
  } catch {
    // ignore
  }
}

export function SettingsAppearance() {
  const { t, fmt } = useI18n();
  const settings = useSettingsStore((s) => s.settings);
  const update = useSettingsStore((s) => s.update);
  const resetAppearance = useSettingsStore((s) => s.resetAppearance);

  const [customFonts, setCustomFonts] = useState<string[]>(() => loadStoredFonts());
  const [resetOpen, setResetOpen] = useState(false);
  const fontInputRef = useRef<HTMLInputElement>(null);

  const fontOptions = useMemo(() => {
    const names = [...new Set([...SUBTITLE_FONT_OPTIONS, ...customFonts, settings.fontFamily])].filter(Boolean);
    return names.map((name) => ({ id: name, label: name }));
  }, [customFonts, settings.fontFamily]);

  const weightOptions = SUBTITLE_FONT_WEIGHT_OPTIONS.map((w) => ({
    id: String(w),
    label: w === 400 ? t.settings.appearance.weight400 : w === 500 ? t.settings.appearance.weight500 : t.settings.appearance.weight700,
  }));

  const alignOptions = [
    { value: "left", label: t.settings.appearance.alignLeft },
    { value: "center", label: t.settings.appearance.alignCenter },
    { value: "right", label: t.settings.appearance.alignRight },
  ];

  const handleImportFont = async (file: File | undefined | null) => {
    if (!file) return;
    const name = file.name.replace(/\.(ttf|otf|woff2?)$/i, "") || "CustomFont";
    try {
      const buffer = await file.arrayBuffer();
      const face = new FontFace(name, buffer);
      await face.load();
      document.fonts.add(face);
    } catch {
      // Even if FontFace fails, still register the name so the setting is visible.
    }
    const nextFonts = Array.from(new Set([...customFonts, name]));
    setCustomFonts(nextFonts);
    saveStoredFonts(nextFonts);
    update({ fontFamily: name });
    notifySuccess(fmt(t.settings.appearance.importFontDone, { name }));
  };

  const previewAlignment = positionAlignment(settings.overlayPosition);
  const previewCardStyle = buildSubtitleCardStyle(settings, false);
  const previewSourceStyle = {
    fontFamily: settings.fontFamily,
    fontSize: Math.max(12, settings.fontSize * 0.55),
    letterSpacing: settings.letterSpacing,
    textAlign: settings.textAlign,
    textTransform: settings.textTransform,
  } as const;
  const previewText = applyTextAppearance(t.settings.appearance.previewSample, settings);
  const previewCut = Math.max(1, Math.floor(previewText.length * 0.62));
  const previewStable = previewText.slice(0, previewCut);
  const previewAdded = previewText.slice(previewCut);
  const previewSource = applyTextAppearance(t.settings.appearance.previewSource, settings);

  const selectedPosition = POSITIONS.find((p) => p.key === settings.overlayPosition) ?? POSITIONS[7];

  return (
    <SettingsSection title={t.settings.appearance.title} description={t.settings.appearance.desc}>

      <SettingsCard title={t.settings.appearance.themeTitle} description={t.settings.appearance.themeDesc}>
        <SettingRow label={t.settings.appearance.themeTitle}>
          <RadioGroup
            value={settings.theme}
            onChange={(value) => update({ theme: value as AppearanceTheme })}
            orientation="horizontal"
            aria-label={t.settings.appearance.themeTitle}
            className="gap-x-4 gap-y-2"
          >
            <Radio value="system">
              <Radio.Content className="group gap-2 text-body leading-detail font-medium">
                <Radio.Control
                  className={`size-4 shrink-0 rounded-full ${choiceControlClass(settings.theme === "system")}`}
                >
                  <Radio.Indicator />
                </Radio.Control>
                <Monitor className="size-4 text-muted" aria-hidden="true" />
                {t.settings.appearance.themeSystem}
              </Radio.Content>
            </Radio>
            <Radio value="dark">
              <Radio.Content className="group gap-2 text-body leading-detail font-medium">
                <Radio.Control
                  className={`size-4 shrink-0 rounded-full ${choiceControlClass(settings.theme === "dark")}`}
                >
                  <Radio.Indicator />
                </Radio.Control>
                <Moon className="size-4 text-muted" aria-hidden="true" />
                {t.settings.appearance.themeDark}
              </Radio.Content>
            </Radio>
            <Radio value="light">
              <Radio.Content className="group gap-2 text-body leading-detail font-medium">
                <Radio.Control
                  className={`size-4 shrink-0 rounded-full ${choiceControlClass(settings.theme === "light")}`}
                >
                  <Radio.Indicator />
                </Radio.Control>
                <Sun className="size-4 text-muted" aria-hidden="true" />
                {t.settings.appearance.themeLight}
              </Radio.Content>
            </Radio>
          </RadioGroup>
        </SettingRow>
      </SettingsCard>

      <SettingsCard title={t.settings.appearance.fontTitle} description={t.settings.appearance.fontDesc}>
        <SettingRow label={t.settings.appearance.fontFamily}>
          <div className="flex flex-wrap items-center gap-2">
            <SelectField
              hideLabel
              ariaLabel={t.settings.appearance.fontFamily}
              value={settings.fontFamily}
              onChange={(value) => update({ fontFamily: value })}
              options={fontOptions}
              className="w-52"
            />
            <input
              ref={fontInputRef}
              type="file"
              accept=".ttf,.otf,.woff,.woff2"
              className="hidden"
              tabIndex={-1}
              aria-hidden="true"
              onChange={(e) => {
                const file = e.target.files?.[0];
                void handleImportFont(file);
                e.target.value = "";
              }}
            />
            <Button size="sm" variant="secondary" onPress={() => fontInputRef.current?.click()}>
              <Upload className="size-4" aria-hidden="true" />
              {t.settings.appearance.importFont}
            </Button>
          </div>
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.appearance.fontWeight} controlClassName="sm:w-48">
          <SelectField
            hideLabel
            ariaLabel={t.settings.appearance.fontWeight}
            value={String(settings.fontWeight)}
            onChange={(value) => update({ fontWeight: Number(value) })}
            options={weightOptions}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.appearance.fontSize}
          description={t.settings.appearance.fontSizeDesc}
          controlClassName="sm:w-64"
        >
          <SliderField
            hideLabel
            ariaLabel={t.settings.appearance.fontSize}
            value={settings.fontSize}
            onChange={(value) => update({ fontSize: value })}
            minValue={12}
            maxValue={64}
            step={1}
            formatValue={(v) => `${v} px`}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.appearance.letterSpacing}
          description={t.settings.appearance.letterSpacingDesc}
          controlClassName="sm:w-64"
        >
          <SliderField
            hideLabel
            ariaLabel={t.settings.appearance.letterSpacing}
            value={settings.letterSpacing}
            onChange={(value) => update({ letterSpacing: value })}
            minValue={-1}
            maxValue={2}
            step={0.1}
            formatValue={(v) => `${v.toFixed(1)} px`}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.appearance.lineHeight}
          description={t.settings.appearance.lineHeightDesc}
          controlClassName="sm:w-64"
        >
          <SliderField
            hideLabel
            ariaLabel={t.settings.appearance.lineHeight}
            value={settings.lineHeight}
            onChange={(value) => update({ lineHeight: value })}
            minValue={1}
            maxValue={2.2}
            step={0.05}
            formatValue={(v) => v.toFixed(2)}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.appearance.textAlign}>
          <div className="flex items-center gap-2">
            <RadioGroup
              value={settings.textAlign}
              onChange={(value) => update({ textAlign: value as TextAlignOption })}
              orientation="horizontal"
              aria-label={t.settings.appearance.textAlign}
              className="gap-3"
            >
              <Radio value="left">
                <Radio.Content className="group gap-2">
                  <Radio.Control
                    className={`size-4 shrink-0 rounded-full ${choiceControlClass(settings.textAlign === "left")}`}
                  >
                    <Radio.Indicator />
                  </Radio.Control>
                  <AlignLeft className="size-4" aria-hidden="true" />
                  <span className="sr-only">{t.settings.appearance.alignLeft}</span>
                </Radio.Content>
              </Radio>
              <Radio value="center">
                <Radio.Content className="group gap-2">
                  <Radio.Control
                    className={`size-4 shrink-0 rounded-full ${choiceControlClass(settings.textAlign === "center")}`}
                  >
                    <Radio.Indicator />
                  </Radio.Control>
                  <AlignCenter className="size-4" aria-hidden="true" />
                  <span className="sr-only">{t.settings.appearance.alignCenter}</span>
                </Radio.Content>
              </Radio>
              <Radio value="right">
                <Radio.Content className="group gap-2">
                  <Radio.Control
                    className={`size-4 shrink-0 rounded-full ${choiceControlClass(settings.textAlign === "right")}`}
                  >
                    <Radio.Indicator />
                  </Radio.Control>
                  <AlignRight className="size-4" aria-hidden="true" />
                  <span className="sr-only">{t.settings.appearance.alignRight}</span>
                </Radio.Content>
              </Radio>
            </RadioGroup>
            <span className="text-xs text-muted">
              {settings.textAlign === "left"
                ? t.settings.appearance.alignLeft
                : settings.textAlign === "right"
                  ? t.settings.appearance.alignRight
                  : t.settings.appearance.alignCenter}
            </span>
          </div>
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.appearance.textTransform}
          description={t.settings.appearance.textTransformDesc}
        >
          <SwitchField
            checked={settings.textTransform === "uppercase"}
            onChange={(checked) => update({ textTransform: checked ? "uppercase" : "none" })}
            ariaLabel={t.settings.appearance.textTransform}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.appearance.fullwidth}
          description={t.settings.appearance.fullwidthDesc}
        >
          <SwitchField
            checked={settings.fullwidthNormalize}
            onChange={(checked) => update({ fullwidthNormalize: checked })}
            ariaLabel={t.settings.appearance.fullwidth}
          />
        </SettingRow>
      </SettingsCard>

      <SettingsCard title={t.settings.appearance.outlineTitle} description={t.settings.appearance.outlineDesc}>
        <SettingRow label={t.settings.appearance.outlineWidth} controlClassName="sm:w-64">
          <SliderField
            hideLabel
            ariaLabel={t.settings.appearance.outlineWidth}
            value={settings.outlineWidth}
            onChange={(value) => update({ outlineWidth: value })}
            minValue={0}
            maxValue={4}
            step={0.5}
            formatValue={(v) => `${v.toFixed(1)} px`}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.appearance.outlineColor} align="start" controlClassName="flex-col items-start gap-2 sm:items-end">
          <ColorInputField
            label={t.settings.appearance.outlineColor}
            value={settings.outlineColor}
            onChange={(hex) => update({ outlineColor: hex })}
          />
          <ColorSwatchPicker
            aria-label={t.settings.appearance.outlineColor}
            value={settings.outlineColor}
            onChange={(color) => update({ outlineColor: color.toString("hex") })}
            size="xs"
            variant="circle"
            className="max-w-[220px] justify-end"
          >
            {SUBTITLE_COLOR_PRESETS.map((preset) => (
              <ColorSwatchPicker.Item key={preset} color={preset} aria-label={preset}>
                <ColorSwatchPicker.Swatch />
              </ColorSwatchPicker.Item>
            ))}
          </ColorSwatchPicker>
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.appearance.shadowEnabled}>
          <SwitchField
            checked={settings.shadowEnabled}
            onChange={(checked) => update({ shadowEnabled: checked })}
            ariaLabel={t.settings.appearance.shadowEnabled}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.appearance.shadowBlur} controlClassName="sm:w-64">
          <SliderField
            hideLabel
            ariaLabel={t.settings.appearance.shadowBlur}
            value={settings.shadowBlur}
            onChange={(value) => update({ shadowBlur: value })}
            minValue={0}
            maxValue={12}
            step={1}
            formatValue={(v) => `${v} px`}
            isDisabled={!settings.shadowEnabled}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.appearance.shadowOffset} controlClassName="sm:w-64">
          <SliderField
            hideLabel
            ariaLabel={t.settings.appearance.shadowOffset}
            value={settings.shadowOffset}
            onChange={(value) => update({ shadowOffset: value })}
            minValue={0}
            maxValue={8}
            step={1}
            formatValue={(v) => `${v} px`}
            isDisabled={!settings.shadowEnabled}
          />
        </SettingRow>
      </SettingsCard>

      <SettingsCard title={t.settings.appearance.bgTitle}>
        <SettingRow label={t.settings.appearance.bgColor} align="start" controlClassName="flex-col items-start gap-2 sm:items-end">
          <ColorInputField
            label={t.settings.appearance.bgColor}
            value={settings.bgColor}
            onChange={(hex) => update({ bgColor: hex })}
          />
          <ColorSwatchPicker
            aria-label={t.settings.appearance.bgColor}
            value={settings.bgColor}
            onChange={(color) => update({ bgColor: color.toString("hex") })}
            size="xs"
            variant="square"
            className="max-w-[200px] justify-end"
          >
            {SUBTITLE_BG_COLOR_PRESETS.map((preset) => (
              <ColorSwatchPicker.Item key={preset} color={preset} aria-label={preset}>
                <ColorSwatchPicker.Swatch />
              </ColorSwatchPicker.Item>
            ))}
          </ColorSwatchPicker>
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.appearance.bgOpacity} controlClassName="sm:w-64">
          <SliderField
            hideLabel
            ariaLabel={t.settings.appearance.bgOpacity}
            value={settings.bgOpacity}
            onChange={(value) => update({ bgOpacity: value })}
            minValue={0}
            maxValue={1}
            step={0.05}
            formatValue={(v) => `${Math.round(v * 100)}%`}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow label={t.settings.appearance.bgRadius} controlClassName="sm:w-64">
          <SliderField
            hideLabel
            ariaLabel={t.settings.appearance.bgRadius}
            value={settings.bgRadius}
            onChange={(value) => update({ bgRadius: value })}
            minValue={0}
            maxValue={24}
            step={1}
            formatValue={(v) => `${v} px`}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.appearance.overlayOpacity}
          description={t.settings.appearance.overlayOpacityDesc}
          controlClassName="sm:w-64"
        >
          <SliderField
            hideLabel
            ariaLabel={t.settings.appearance.overlayOpacity}
            value={settings.overlayOpacity}
            onChange={(value) => update({ overlayOpacity: value })}
            minValue={0.2}
            maxValue={1}
            step={0.05}
            formatValue={(v) => `${Math.round(v * 100)}%`}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.appearance.overlayPosition}
          description={t.settings.appearance.overlayPositionDesc}
          align="start"
        >
          <div className="flex flex-col items-end gap-1.5">
            <div className="grid w-fit grid-cols-3 gap-1" role="group" aria-label={t.settings.appearance.overlayPosition}>
              {POSITIONS.map((pos) => {
                const selected = settings.overlayPosition === pos.key;
                const label = t.settings.appearance[pos.labelKey];
                return (
                  <Tooltip key={pos.key} delay={150}>
                    <Button
                      isIconOnly
                      size="sm"
                      variant={selected ? "primary" : "secondary"}
                      aria-label={label}
                      aria-pressed={selected}
                      onPress={() => update({ overlayPosition: pos.key })}
                    >
                      <span
                        aria-hidden="true"
                        className={[
                          "block size-2 rounded-xs",
                          selected ? "bg-accent-foreground" : "bg-muted",
                        ].join(" ")}
                      />
                    </Button>
                    <Tooltip.Content>
                      <p className="text-xs">{label}</p>
                    </Tooltip.Content>
                  </Tooltip>
                );
              })}
            </div>
            <span className="text-xs text-muted">
              {t.settings.appearance[selectedPosition.labelKey]}
            </span>
          </div>
        </SettingRow>
      </SettingsCard>

      <SettingsCard title={t.settings.appearance.overlayTitle} description={t.settings.appearance.overlayDesc}>
        <SettingRow
          label={t.settings.appearance.overlayBlur}
          description={t.settings.appearance.overlayBlurDesc}
        >
          <SwitchField
            checked={settings.overlayBlur}
            onChange={(checked) => update({ overlayBlur: checked })}
            ariaLabel={t.settings.appearance.overlayBlur}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.appearance.clickThrough}
          description={t.settings.appearance.clickThroughDesc}
        >
          <SwitchField
            checked={settings.overlayClickThrough}
            onChange={(checked) => {
              update({ overlayClickThrough: checked });
              void import("@/lib/ipc").then(({ api }) => api.setClickThrough(checked)).catch(() => {});
            }}
            ariaLabel={t.settings.appearance.clickThrough}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.appearance.showToolbar}
          description={t.settings.appearance.showToolbarDesc}
        >
          <SwitchField
            checked={settings.overlayShowToolbar}
            onChange={(checked) => update({ overlayShowToolbar: checked })}
            ariaLabel={t.settings.appearance.showToolbar}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.appearance.maxLines}
          description={t.settings.appearance.maxLinesDesc}
          controlClassName="sm:w-64"
        >
          <SliderField
            hideLabel
            ariaLabel={t.settings.appearance.maxLines}
            value={settings.overlayMaxLines}
            onChange={(value) => update({ overlayMaxLines: value })}
            minValue={1}
            maxValue={3}
            step={1}
            formatValue={(v) => `${v}`}
          />
        </SettingRow>
        <RowDivider />
        <SettingRow
          label={t.settings.appearance.idleFade}
          description={t.settings.appearance.idleFadeDesc}
        >
          <SwitchField
            checked={settings.overlayIdleFade}
            onChange={(checked) => update({ overlayIdleFade: checked })}
            ariaLabel={t.settings.appearance.idleFade}
          />
        </SettingRow>
      </SettingsCard>

      <SettingsCard title={t.settings.appearance.previewTitle} description={t.settings.appearance.previewDesc}>
        <div className="py-3">
          <div
            data-preview
            className="dark relative h-64 w-full overflow-hidden rounded-xl border border-separator bg-background"
          >
            <span className="absolute top-2 left-3 z-10 text-caption text-muted">
              {t.settings.appearance.previewBgTitle} · {t.settings.appearance.previewOverlayHint}
            </span>
            <div
              className={[
                "flex h-full w-full p-5 pt-8",
                previewAlignment.v === "start"
                  ? "items-start"
                  : previewAlignment.v === "center"
                    ? "items-center"
                    : "items-end",
                previewAlignment.h === "start"
                  ? "justify-start"
                  : previewAlignment.h === "center"
                    ? "justify-center"
                    : "justify-end",
              ].join(" ")}
            >
              <div
                className={[
                  "dark max-w-full",
                  settings.overlayBlur ? "backdrop-blur-md" : "",
                ].join(" ")}
                style={{ opacity: settings.overlayOpacity }}
              >
                <div className="text-foreground" style={previewCardStyle}>
                  {settings.subtitleContent !== "source" ? (
                    <p className="break-words">
                      <span>{previewStable}</span>
                      <span className="text-accent">{previewAdded}</span>
                      <span aria-hidden="true" className="ml-0.5 inline-block animate-pulse text-accent">
                        ▌
                      </span>
                    </p>
                  ) : null}
                  {settings.subtitleContent === "source" ? (
                    <p className="break-words">{previewSource}</p>
                  ) : null}
                  {settings.subtitleContent === "bilingual" && settings.showSource ? (
                    <p className="mt-1 break-words text-foreground/80" style={previewSourceStyle}>
                      {previewSource}
                    </p>
                  ) : null}
                </div>
              </div>
            </div>
          </div>
        </div>
      </SettingsCard>

      <SettingsCard
        title={t.settings.appearance.resetTitle}
        description={t.settings.appearance.resetDesc}
        footer={
          <Button size="sm" variant="danger-soft" onPress={() => setResetOpen(true)}>
            <RotateCcw className="size-4" aria-hidden="true" />
            {t.settings.appearance.resetButton}
          </Button>
        }
      >
        <span className="sr-only">{t.settings.appearance.resetDesc}</span>
      </SettingsCard>

      <ConfirmDialog
        isOpen={resetOpen}
        onOpenChange={setResetOpen}
        title={t.settings.appearance.resetConfirmTitle}
        description={t.settings.appearance.resetConfirmBody}
        confirmLabel={t.settings.appearance.resetButton}
        cancelLabel={t.common.cancel}
        tone="danger"
        icon={<RotateCcw className="size-4" aria-hidden="true" />}
        onConfirm={() => {
          resetAppearance();
          notifyInfo(t.settings.appearance.resetDone);
        }}
      />
    </SettingsSection>
  );
}
