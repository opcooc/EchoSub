import { Button, Modal } from "@heroui/react";
import { TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";
import { useState } from "react";

interface ConfirmDialogProps {
  isOpen: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description: string;
  confirmLabel: string;
  cancelLabel: string;
  onConfirm: () => void | Promise<void>;
  tone?: "danger" | "primary";
  icon?: ReactNode;
  size?: "xs" | "sm" | "md";
}

/** Modal-based confirmation (never window.confirm) with pending state. */
export function ConfirmDialog({
  isOpen,
  onOpenChange,
  title,
  description,
  confirmLabel,
  cancelLabel,
  onConfirm,
  tone = "danger",
  icon,
  size = "sm",
}: ConfirmDialogProps) {
  const [pending, setPending] = useState(false);

  const handleConfirm = async () => {
    setPending(true);
    try {
      await onConfirm();
      onOpenChange(false);
    } finally {
      setPending(false);
    }
  };

  return (
    <Modal.Backdrop
      isOpen={isOpen}
      onOpenChange={(open) => {
        if (!pending) onOpenChange(open);
      }}
      isDismissable={!pending}
      isKeyboardDismissDisabled={pending}
    >
      <Modal.Container size={size}>
        <Modal.Dialog>
          <Modal.CloseTrigger aria-label="Close" />
          <Modal.Header>
            <Modal.Icon
              className={
                tone === "danger"
                  ? "size-8 rounded-md bg-danger-soft text-danger-soft-foreground"
                  : "size-8 rounded-md bg-default text-foreground"
              }
            >
              {icon ?? <TriangleAlert className="size-4" aria-hidden="true" />}
            </Modal.Icon>
            <Modal.Heading className="text-[15px] leading-[1.4] font-semibold tracking-[-0.01em]">
              {title}
            </Modal.Heading>
          </Modal.Header>
          <Modal.Body>
            <p className="text-[12.5px] leading-[1.45] text-muted">{description}</p>
          </Modal.Body>
          <Modal.Footer>
            <Button slot="close" variant="secondary" isDisabled={pending}>
              {cancelLabel}
            </Button>
            <Button
              variant={tone === "danger" ? "danger" : "primary"}
              isPending={pending}
              onPress={() => void handleConfirm()}
            >
              {confirmLabel}
            </Button>
          </Modal.Footer>
        </Modal.Dialog>
      </Modal.Container>
    </Modal.Backdrop>
  );
}
