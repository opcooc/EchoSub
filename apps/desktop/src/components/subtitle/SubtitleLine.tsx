import { Chip } from "@heroui/react";
import { Mic, Users } from "lucide-react";
import { useI18n } from "@/lib/i18n";
import {
  applyTextAppearance,
  buildSubtitleTextStyle,
  resolveSubtitleDisplay,
} from "@/lib/subtitleStyle";
import type { AppSettings } from "@/lib/types";
import type { SubtitleEntry } from "@/stores/subtitles";
import { RevisionText } from "./RevisionText";

interface SubtitleLineProps {
  entry: SubtitleEntry;
  settings: AppSettings;
  className?: string;
}

/** Speaker chip with text + icon + semantic color (never color alone). */
export function SpeakerChip({ speaker, size = "sm" }: { speaker: "their" | "mine"; size?: "sm" | "md" | "lg" }) {
  const { t } = useI18n();
  const isThem = speaker === "their";
  return (
    <Chip color={isThem ? "accent" : "success"} variant="soft" size={size}>
      {isThem ? <Users className="size-3" aria-hidden="true" /> : <Mic className="size-3" aria-hidden="true" />}
      <Chip.Label>{isThem ? t.speaker.their : t.speaker.mine}</Chip.Label>
    </Chip>
  );
}

export function SubtitleLine({ entry, settings, className }: SubtitleLineProps) {
  const { t } = useI18n();
  const display = resolveSubtitleDisplay(settings, entry.speaker);
  const textStyle = buildSubtitleTextStyle(settings, true);
  const sourceStyle = {
    fontFamily: settings.fontFamily,
    letterSpacing: settings.letterSpacing,
    textAlign: settings.textAlign,
    textTransform: settings.textTransform,
  } as const;
  const source = applyTextAppearance(entry.source, settings);
  const primaryIsTranslation = display.showTranslation;

  return (
    <li
      className={["flex max-w-[65ch] flex-col gap-1.5", className].filter(Boolean).join(" ")}
      data-speaker={entry.speaker}
      data-final={entry.isFinal}
    >
      <div className="flex items-center gap-1.5">
        <SpeakerChip speaker={entry.speaker} size="sm" />
        <span className="text-[11px] leading-5 text-muted">
          {entry.isFinal ? t.live.final : t.live.partial}
        </span>
      </div>

      {display.showSource && display.showTranslation && entry.source ? (
        <p className="text-[12.5px] leading-[1.45] break-words text-muted" style={sourceStyle}>
          {source}
        </p>
      ) : null}

      {display.showTranslation && entry.text ? (
        <p className="break-words text-foreground" style={textStyle}>
          <RevisionText
            prev={entry.prevText}
            text={entry.text}
            isFinal={entry.isFinal}
            appearance={settings}
            showCursor={primaryIsTranslation}
          />
        </p>
      ) : null}

      {display.showSource && !display.showTranslation && entry.source ? (
        <p className="break-words text-foreground" style={textStyle}>
          <RevisionText
            prev={entry.prevSource}
            text={entry.source}
            isFinal={entry.isFinal}
            appearance={settings}
          />
        </p>
      ) : null}
    </li>
  );
}
