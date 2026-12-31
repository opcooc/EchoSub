import type { AppSettings, ModelInfo } from "./types";

export interface RequiredModelStatus {
  /** TinyLID automatic language identification model downloaded. */
  langid: boolean;
  /** At least one TinyASR GGUF language pack downloaded. */
  langpack: boolean;
  /** Selected local MT model downloaded (or not needed when using cloud MT). */
  mt: boolean;
  /** All mandatory models are present — the app is usable. */
  ready: boolean;
  langidModel?: ModelInfo;
  packModel?: ModelInfo;
  mtModel?: ModelInfo;
}

/**
 * The installer ships WITHOUT any model files. Before capture can start the
 * user must download the required remote models:
 *
 * 1. TinyLID language identification model (78 languages, ~3.7 MiB),
 * 2. at least one TinyASR GGUF language pack,
 * 3. the selected translation model when using the local engine.
 */
export function getRequiredModelStatus(
  models: ModelInfo[],
  settings: Pick<AppSettings, "engineType" | "localModelId">,
): RequiredModelStatus {
  if (models.length === 0) {
    return { langid: false, langpack: false, mt: false, ready: false };
  }
  const langidModel = models.find((m) => m.kind === "langid");
  const langid = !langidModel || langidModel.state === "downloaded";

  const packModel = models.find((m) => m.kind === "langpack" && m.state === "downloaded");
  const langpack = packModel !== undefined;

  const wantedMt =
    models.find((m) => m.kind === "mt" && m.id === settings.localModelId) ??
    models.find((m) => m.kind === "mt");
  const mtNeeded = settings.engineType === "local" && models.some((m) => m.kind === "mt");
  const mt = !mtNeeded || wantedMt?.state === "downloaded";

  return {
    langid,
    langpack,
    mt,
    ready: langid && langpack && mt,
    langidModel,
    packModel,
    mtModel: wantedMt,
  };
}

/** Human-readable list of what is still missing (used as a toast message). */
export function missingRequirementLabels(status: RequiredModelStatus): string[] {
  const missing: string[] = [];
  if (!status.langid) missing.push("TinyLID");
  if (!status.langpack) missing.push("TinyASR GGUF 语言包");
  if (!status.mt) missing.push("翻译模型");
  return missing;
}
