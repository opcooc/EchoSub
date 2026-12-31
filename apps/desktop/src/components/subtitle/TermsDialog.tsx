import { Button, Modal } from "@heroui/react";
import { BookOpen, Download, FileSpreadsheet, Upload } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { TextAreaField } from "@/components/common/Controls";
import { downloadTextFile } from "@/lib/download";
import { useI18n } from "@/lib/i18n";
import { api, errorText } from "@/lib/ipc";
import { notifyError, notifyInfo, notifySuccess } from "@/lib/notify";
import { useUiStore } from "@/stores/ui";
import type { Term } from "@/lib/types";

function parseTerms(text: string): { terms: Term[]; invalid: Array<{ line: number; text: string }> } {
  const terms: Term[] = [];
  const invalid: Array<{ line: number; text: string }> = [];
  text.split(/\r?\n/).forEach((raw, index) => {
    const line = raw.trim();
    if (!line || line.startsWith("#")) return;
    const match = /^(.*?)\s*(?:→|->|\t)\s*(.*)$/.exec(line);
    if (!match || !match[1].trim() || !match[2].trim()) {
      invalid.push({ line: index + 1, text: line });
      return;
    }
    terms.push({ src: match[1].trim(), dst: match[2].trim() });
  });
  return { terms, invalid };
}

function splitCsvLine(line: string): string[] {
  const cells: string[] = [];
  let current = "";
  let quoted = false;
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (quoted) {
      if (ch === '"') {
        if (line[i + 1] === '"') {
          current += '"';
          i += 1;
        } else {
          quoted = false;
        }
      } else {
        current += ch;
      }
    } else if (ch === '"') {
      quoted = true;
    } else if (ch === ",") {
      cells.push(current);
      current = "";
    } else {
      current += ch;
    }
  }
  cells.push(current);
  return cells;
}

function csvEscape(value: string): string {
  if (/[",\n]/.test(value)) return `"${value.replace(/"/g, '""')}"`;
  return value;
}

export function TermsDialog() {
  const { t, fmt } = useI18n();
  const open = useUiStore((s) => s.termsOpen);
  const close = useUiStore((s) => s.closeTerms);
  const [text, setText] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [loading, setLoading] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    let alive = true;
    setLoading(true);
    setError(null);
    api
      .getTerms()
      .then((terms) => {
        if (!alive) return;
        setText(terms.map((x) => `${x.src} → ${x.dst}`).join("\n"));
      })
      .catch((err) => {
        if (alive) setError(errorText(err));
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [open]);

  const handleSave = async () => {
    const { terms, invalid } = parseTerms(text);
    if (invalid.length > 0) {
      setError(fmt(t.settings.terms.lineError, { line: invalid[0].line, text: invalid[0].text }));
      return;
    }
    setError(null);
    setSaving(true);
    try {
      await api.saveTerms(terms);
      notifySuccess(t.settings.terms.saved);
      close();
    } catch (err) {
      setError(errorText(err));
      notifyError(errorText(err));
    } finally {
      setSaving(false);
    }
  };

  const handleExport = () => {
    const { terms } = parseTerms(text);
    const csv = ["source,target", ...terms.map((x) => `${csvEscape(x.src)},${csvEscape(x.dst)}`)].join("\n");
    downloadTextFile("echosub-terms.csv", csv, "text/csv;charset=utf-8");
    notifyInfo(t.settings.terms.exported);
  };

  const handleImportFile = async (file: File | undefined | null) => {
    if (!file) return;
    try {
      const raw = await file.text();
      const lines = raw.split(/\r?\n/).map((x) => x.trim()).filter(Boolean);
      const pairs: Term[] = [];
      for (const line of lines) {
        if (line.includes("→") || line.includes("->")) {
          const match = /^(.*?)\s*(?:→|->|\t)\s*(.*)$/.exec(line);
          if (match && match[1].trim() && match[2].trim()) {
            pairs.push({ src: match[1].trim(), dst: match[2].trim() });
          }
          continue;
        }
        const cells = splitCsvLine(line);
        if (cells.length >= 2) {
          const src = (cells[0] ?? "").trim();
          const dst = (cells[1] ?? "").trim();
          if (!src && !dst) continue;
          if (/^(source|原文|src)$/i.test(src)) continue;
          if (src && dst) pairs.push({ src, dst });
        }
      }
      if (pairs.length === 0) {
        setError(t.settings.terms.importFailed);
        return;
      }
      setText(pairs.map((x) => `${x.src} → ${x.dst}`).join("\n"));
      setError(null);
      notifyInfo(fmt(t.settings.terms.imported, { n: pairs.length }));
    } catch (err) {
      setError(errorText(err));
      notifyError(t.settings.terms.importFailed, errorText(err));
    }
  };

  return (
    <Modal.Backdrop
      isOpen={open}
      onOpenChange={(next) => {
        if (!next && !saving) close();
      }}
      isDismissable={!saving}
    >
      <Modal.Container size="lg">
        <Modal.Dialog className="sm:max-w-[512px]">
          <Modal.CloseTrigger aria-label={t.common.close} />
          <Modal.Header>
            <Modal.Icon className="size-8 rounded-md bg-default text-foreground">
              <BookOpen className="size-4" aria-hidden="true" />
            </Modal.Icon>
            <Modal.Heading className="text-[15px] leading-[1.4] font-semibold tracking-[-0.01em]">
              {t.settings.terms.title}
            </Modal.Heading>
          </Modal.Header>
          <Modal.Body className="flex flex-col gap-3">
            <p className="text-[12.5px] leading-[1.45] text-muted">{t.settings.terms.desc}</p>
            <TextAreaField
              hideLabel
              ariaLabel={t.settings.terms.title}
              value={text}
              onChange={(value) => {
                setText(value);
                if (error) setError(null);
              }}
              placeholder={t.settings.terms.placeholder}
              rows={10}
              description={t.settings.terms.helper}
              errorMessage={error ?? undefined}
              isDisabled={loading || saving}
            />
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <input
                  ref={fileInputRef}
                  type="file"
                  accept=".csv,.txt,text/csv,text/plain"
                  className="hidden"
                  tabIndex={-1}
                  aria-hidden="true"
                  onChange={(e) => {
                    const file = e.target.files?.[0];
                    void handleImportFile(file);
                    e.target.value = "";
                  }}
                />
                <Button
                  size="sm"
                  variant="secondary"
                  onPress={() => fileInputRef.current?.click()}
                >
                  <FileSpreadsheet className="size-3.5" aria-hidden="true" />
                  {t.settings.terms.importCsv}
                </Button>
                <Button size="sm" variant="ghost" onPress={handleExport}>
                  <Download className="size-3.5" aria-hidden="true" />
                  {t.settings.terms.export}
                </Button>
              </div>
              <span className="inline-flex items-center gap-1.5 text-xs leading-[1.4] text-muted">
                <Upload className="size-3 shrink-0" aria-hidden="true" />
                {t.settings.terms.desc}
              </span>
            </div>
          </Modal.Body>
          <Modal.Footer>
            <Button variant="secondary" isDisabled={saving} onPress={close}>
              {t.settings.terms.cancel}
            </Button>
            <Button isPending={saving} isDisabled={loading} onPress={() => void handleSave()}>
              {t.settings.terms.save}
            </Button>
          </Modal.Footer>
        </Modal.Dialog>
      </Modal.Container>
    </Modal.Backdrop>
  );
}
