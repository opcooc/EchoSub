import {
  applyTextAppearance,
  buildSubtitleCardStyle,
  resolveSubtitleDisplay,
} from "@/lib/subtitleStyle";
import type { AppSettings } from "@/lib/types";
import type { SubtitleEntry } from "@/stores/subtitles";
import { RevisionText } from "./RevisionText";

interface OverlayBarProps {
  entries: SubtitleEntry[];
  settings: AppSettings;
  idle: boolean;
}

/**
 * The subtitle layer of the overlay window. Everything visual here comes from
 * user subtitle-appearance settings via inline styles (the sole exception to
 * the no-custom-style rule); colors stay semantic via `text-foreground`.
 */
export function OverlayBar({ entries, settings, idle }: OverlayBarProps) {
  if (entries.length === 0) return null;

  const cardStyle = buildSubtitleCardStyle(settings, false);
  const sourceStyle = {
    fontFamily: settings.fontFamily,
    fontSize: Math.max(10, settings.fontSize * 0.55),
    fontWeight: 400,
    letterSpacing: settings.letterSpacing,
    lineHeight: 1.35,
    textAlign: settings.textAlign,
    textTransform: settings.textTransform,
  } as const;

  return (
    <div
      data-tauri-drag-region
      className={[
        "dark max-w-full text-foreground",
        settings.overlayBlur ? "backdrop-blur-md" : "",
      ].join(" ")}
      style={{
        ...cardStyle,
        opacity: idle ? 0.4 : settings.overlayOpacity,
        transition: "opacity 180ms ease",
      }}
    >
      <div className="flex flex-col gap-2">
        {entries.map((entry) => {
          const display = resolveSubtitleDisplay(settings, entry.speaker);
          const translationPrimary = display.showTranslation;
          const sourceOnly = display.showSource && !display.showTranslation;
          return (
            <div key={`${entry.utteranceId}-${entry.speaker}`} data-tauri-drag-region className="flex flex-col gap-1">
              {translationPrimary && entry.text ? (
                <p className="break-words">
                  <RevisionText
                    prev={entry.prevText}
                    text={entry.text}
                    isFinal={entry.isFinal}
                    appearance={settings}
                  />
                </p>
              ) : null}

              {sourceOnly && entry.source ? (
                <p className="break-words">
                  <RevisionText
                    prev={entry.prevSource}
                    text={entry.source}
                    isFinal={entry.isFinal}
                    appearance={settings}
                  />
                </p>
              ) : null}

              {display.showSource && translationPrimary && entry.source ? (
                <p className="break-words text-foreground/80" style={sourceStyle}>
                  {applyTextAppearance(entry.source, settings)}
                </p>
              ) : null}
            </div>
          );
        })}
      </div>
    </div>
  );
}
