import { Card, Separator } from "@heroui/react";
import type { ReactNode } from "react";

interface SettingRowProps {
  label: string;
  description?: string;
  children: ReactNode;
  /** Classes for the right-hand control container. */
  controlClassName?: string;
  align?: "center" | "start";
  htmlFor?: string;
}

/**
 * Settings section layout modeled after Orca's settings pane:
 * centered 784px column, 24px page heading (leading-tight), 14px description,
 * 40px rhythm between groups and 96px bottom breathing room.
 */
export function SettingsSection({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children: ReactNode;
}) {
  return (
    <div className="mx-auto flex w-full max-w-[784px] flex-col gap-6 pb-24">
      <SettingsPageHeader title={title} description={description} />
      <div className="flex flex-col gap-10">{children}</div>
    </div>
  );
}

/** Page-level settings heading (24px / 1.25) with 14px / 20px description. */
export function SettingsPageHeader({ title, description }: { title: string; description?: string }) {
  return (
    <div className="flex flex-col gap-1">
      <h2 className="text-2xl leading-tight font-semibold tracking-[-0.01em] text-foreground">
        {title}
      </h2>
      {description ? (
        <p className="max-w-3xl text-sm leading-5 text-muted">{description}</p>
      ) : null}
    </div>
  );
}

/** Label-left / control-right row used inside settings cards. */
export function SettingRow({
  label,
  description,
  children,
  controlClassName,
  align = "center",
}: SettingRowProps) {
  // A caller-supplied width (e.g. `sm:w-64`) must win over the default `sm:w-auto`;
  // plain utility class order in the stylesheet is not source order, so omit the
  // default whenever the control container declares its own width.
  const hasControlWidth = Boolean(controlClassName && /(?:^|\s)(?:sm:)?w-/.test(controlClassName));
  // Same for cross-axis alignment (`sm:items-end` in a stacked control column).
  const hasControlAlign = Boolean(controlClassName && /(?:^|\s)(?:sm:)?items-/.test(controlClassName));
  return (
    <div
      className={[
        "flex flex-col gap-2 py-3 sm:flex-row sm:justify-between sm:gap-4",
        align === "start" ? "sm:items-start" : "sm:items-center",
      ].join(" ")}
    >
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <div className="text-sm leading-5 font-medium text-foreground">{label}</div>
        {description ? (
          <p className="mt-0.5 text-[12.5px] leading-[1.35] text-muted">{description}</p>
        ) : null}
      </div>
      <div
        className={[
          "flex w-full min-w-0 shrink-0 flex-wrap gap-2 sm:justify-end",
          hasControlWidth ? "" : "sm:w-auto",
          hasControlAlign ? "" : "items-center",
          hasControlAlign ? "" : align === "start" ? "sm:items-start" : "sm:items-center",
          controlClassName ?? "",
        ].join(" ")}
      >
        {children}
      </div>
    </div>
  );
}

interface SettingsCardProps {
  title: string;
  description?: string;
  children: ReactNode;
  footer?: ReactNode;
  id?: string;
}

export function SettingsCard({ title, description, children, footer, id }: SettingsCardProps) {
  return (
    <Card
      id={id}
      variant="transparent"
      className="w-full gap-0 rounded-xl border border-solid border-separator bg-surface p-0 shadow-none"
    >
      <Card.Header className="px-5 pt-4 pb-2">
        <Card.Title className="text-[15px] leading-[1.4] font-semibold tracking-[-0.01em] text-foreground">
          {title}
        </Card.Title>
        {description ? (
          <Card.Description className="mt-0.5 text-[12.5px] leading-[1.4] text-muted">
            {description}
          </Card.Description>
        ) : null}
      </Card.Header>
      <Card.Content className="flex flex-col gap-0 px-5 pt-0 pb-1">{children}</Card.Content>
      {footer ? (
        <Card.Footer className="flex-col items-start gap-2 border-t border-separator px-5 py-3 sm:flex-row sm:items-center sm:justify-between">
          {footer}
        </Card.Footer>
      ) : null}
    </Card>
  );
}

export function RowDivider() {
  return <Separator className="bg-separator" />;
}
