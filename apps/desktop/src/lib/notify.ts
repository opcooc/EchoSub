import { toast } from "@heroui/react";
import type { ReactNode } from "react";
import type { ToastLevel } from "./types";

export interface NotifyOptions {
  description?: ReactNode;
  timeout?: number;
}

/** Bridge backend/UI notifications onto HeroUI's stackable toast queue. */
export function notify(level: ToastLevel, title: string, message?: string, options?: NotifyOptions): string {
  const opts = {
    description: message ?? options?.description,
    timeout: options?.timeout,
  };
  switch (level) {
    case "success":
      return toast.success(title, opts);
    case "warning":
      return toast.warning(title, opts);
    case "error":
      return toast.danger(title, opts);
    case "info":
    default:
      return toast.info(title, opts);
  }
}

export const notifySuccess = (title: string, description?: string) => notify("success", title, description);
export const notifyInfo = (title: string, description?: string) => notify("info", title, description);
export const notifyWarning = (title: string, description?: string) => notify("warning", title, description);
export const notifyError = (title: string, description?: string) => notify("error", title, description);
