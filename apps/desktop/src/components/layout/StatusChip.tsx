import { Chip, Spinner, Tooltip } from "@heroui/react";
import { CircleAlert, CirclePause, CirclePlay, LoaderCircle } from "lucide-react";
import { useI18n } from "@/lib/i18n";
import { useEngineStore } from "@/stores/engine";

interface StatusChipProps {
  /** `topbar` uses the roomier meeting label; `inline` uses the compact engine state label. */
  context?: "topbar" | "inline";
  className?: string;
}

export function StatusChip({ context = "topbar", className }: StatusChipProps) {
  const { t } = useI18n();
  const status = useEngineStore((s) => s.status);

  let color: "default" | "accent" | "success" | "warning" | "danger" = "default";
  let label = context === "topbar" ? t.status.idleShort : t.status.idle;
  let tip = t.status.idleTip;
  let icon = <CirclePlay className="size-3" aria-hidden="true" />;

  switch (status.state) {
    case "loading":
      color = "accent";
      label = context === "topbar" ? t.status.loadingShort : t.status.loading;
      tip = t.status.loadingTip;
      icon = <Spinner size="sm" className="size-3" />;
      break;
    case "running":
      color = "success";
      label = context === "topbar" ? t.status.runningShort : t.status.running;
      tip = t.status.runningTip;
      icon = <CirclePlay className="size-3" aria-hidden="true" />;
      break;
    case "paused":
      color = "warning";
      label = context === "topbar" ? t.status.pausedShort : t.status.paused;
      tip = t.status.pausedTip;
      icon = <CirclePause className="size-3" aria-hidden="true" />;
      break;
    case "error":
      color = "danger";
      label = context === "topbar" ? t.status.errorShort : t.status.error;
      tip = status.message ? `${t.status.errorTip} ${status.message}` : t.status.errorTip;
      icon = <CircleAlert className="size-3" aria-hidden="true" />;
      break;
    default:
      break;
  }

  return (
    <Tooltip delay={200}>
      <span className={className}>
        <Chip color={color} variant="soft" size="sm" className="tabular-nums">
          {icon}
          <Chip.Label>{label}</Chip.Label>
        </Chip>
      </span>
      <Tooltip.Content>
        <p className="max-w-xs text-xs">{tip}</p>
      </Tooltip.Content>
    </Tooltip>
  );
}

/** Bottom sidebar engine badge: backend + VRAM or loading/idle text. */
export function EngineFooterChip() {
  const { t } = useI18n();
  const status = useEngineStore((s) => s.status);
  const backendName =
    status.backend === "vulkan"
      ? "Vulkan"
      : status.backend === "metal"
        ? "Metal"
        : status.backend === "cpu"
          ? "CPU"
          : status.backend
            ? status.backend.toUpperCase()
            : null;

  let color: "default" | "accent" | "success" | "warning" | "danger" = "default";
  let label = t.status.idle;
  let content: React.ReactNode = <CirclePlay className="size-3" aria-hidden="true" />;

  if (status.state === "loading") {
    color = "accent";
    label = t.status.loading;
    content = <Spinner size="sm" className="size-3" />;
  } else if (status.state === "running" || status.state === "paused") {
    color = status.state === "paused" ? "warning" : "success";
    const vram =
      status.vramMb !== null && status.vramMb !== undefined
        ? `${(status.vramMb / 1024).toFixed(2)} GiB`
        : null;
    label = [backendName ?? "CPU", vram].filter(Boolean).join(" · ");
    content = <CirclePlay className="size-3" aria-hidden="true" />;
  } else if (status.state === "error") {
    color = "danger";
    label = t.status.error;
    content = <LoaderCircle className="size-3" aria-hidden="true" />;
  }

  const tip = [
    status.modelId ? `${t.status.footer}: ${status.modelId}` : t.status.footer,
    status.message ?? null,
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <Tooltip delay={150}>
      <span className="inline-flex">
        <Chip color={color} variant="soft" size="sm" className="max-w-full tabular-nums">
          {content}
          <Chip.Label className="truncate">{label}</Chip.Label>
        </Chip>
      </span>
      <Tooltip.Content>
        <p className="max-w-xs text-xs">{tip}</p>
      </Tooltip.Content>
    </Tooltip>
  );
}
