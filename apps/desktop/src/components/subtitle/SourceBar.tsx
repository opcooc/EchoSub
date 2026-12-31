import { Button, ProgressBar, Separator } from "@heroui/react";
import { Mic, RefreshCw, Volume2 } from "lucide-react";
import { useI18n } from "@/lib/i18n";
import { useEngineStore } from "@/stores/engine";
import { useUiStore } from "@/stores/ui";

type SourceState = "active" | "disabled" | "noInput" | "disconnected";

interface SourceMeterProps {
  icon: React.ReactNode;
  label: string;
  device: string;
  level: number;
  state: SourceState;
  color: "accent" | "success" | "default";
}

function SourceMeter({ icon, label, device, level, state, color }: SourceMeterProps) {
  const { t } = useI18n();
  const statusText =
    state === "disabled"
      ? t.live.sourceDisabled
      : state === "noInput"
        ? t.live.sourceNoInput
        : state === "disconnected"
          ? t.live.sourceDisconnected
          : null;

  return (
    <div className="flex min-w-0 flex-1 items-center gap-2 tabular-nums" data-state={state}>
      <span className="shrink-0 text-muted" aria-hidden="true">
        {icon}
      </span>
      <span className="shrink-0 text-xs font-medium">
        {label}
        <span className="text-muted">:</span>
      </span>
      {state === "active" ? (
        <ProgressBar
          aria-label={label}
          value={Math.round(level * 100)}
          size="sm"
          color={color}
          className="w-16 shrink-0"
        >
          <ProgressBar.Track>
            <ProgressBar.Fill />
          </ProgressBar.Track>
        </ProgressBar>
      ) : null}
      <span
        className={
          statusText ? "truncate text-xs font-medium text-muted" : "truncate text-xs text-muted"
        }
        title={device}
      >
        {statusText ? statusText : device}
      </span>
    </div>
  );
}

export function SourceBar() {
  const { t } = useI18n();
  const status = useEngineStore((s) => s.status);
  const levels = useEngineStore((s) => s.levels);
  const cfg = useEngineStore((s) => s.captureConfig);
  const openSourceDialog = useUiStore((s) => s.openSourceDialog);

  const evaluating = status.state === "running";

  const outputState: SourceState = !cfg || !cfg.outputEnabled
    ? "disabled"
    : cfg.outputDevice === "__disconnected__"
      ? "disconnected"
      : evaluating && levels.output <= 0.012
        ? "noInput"
        : "active";

  const micState: SourceState = !cfg || !cfg.micEnabled
    ? "disabled"
    : cfg.micDevice === "__disconnected__"
      ? "disconnected"
      : evaluating && levels.mic <= 0.012
        ? "noInput"
        : "active";

  const outputDevice =
    cfg?.outputApp ?? cfg?.outputDevice ?? t.live.sourceDefaultOutput;
  const micDevice = cfg?.micDevice ?? t.live.sourceDefaultMic;

  return (
    <div
      className="flex flex-wrap items-center gap-3 rounded-xl border border-separator bg-surface px-4 py-2.5"
      role="group"
      aria-label={t.live.sourceBarAria}
    >
      <SourceMeter
        icon={<Volume2 className="size-4" aria-hidden="true" />}
        label={cfg?.outputApp ? t.live.outputAppLabel.replace("{app}", cfg.outputApp) : t.live.outputLabel}
        device={outputDevice}
        level={levels.output}
        state={outputState}
        color="accent"
      />
      <Separator orientation="vertical" className="hidden h-6 sm:block" />
      <SourceMeter
        icon={<Mic className="size-4" aria-hidden="true" />}
        label={t.live.micLabel}
        device={micDevice}
        level={levels.mic}
        state={micState}
        color="success"
      />
      <Button variant="outline" onPress={openSourceDialog} className="shrink-0">
        <RefreshCw className="size-4" aria-hidden="true" />
        {t.live.changeSource}
      </Button>
    </div>
  );
}
