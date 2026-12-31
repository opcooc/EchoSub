import { applyTextAppearance, splitRevision, type AppearanceSlice } from "@/lib/subtitleStyle";

interface RevisionTextProps {
  prev?: string;
  text: string;
  isFinal: boolean;
  appearance: Pick<AppearanceSlice, "fullwidthNormalize" | "textTransform">;
  className?: string;
  showCursor?: boolean;
}

/**
 * Renders a translated/intermediate line using LCP diffing: the stable prefix
 * keeps the inherited color, the newly added suffix is highlighted with a
 * restrained soft neutral background, and partial lines end with a cursor.
 */
export function RevisionText({
  prev,
  text,
  isFinal,
  appearance,
  className,
  showCursor = true,
}: RevisionTextProps) {
  const next = applyTextAppearance(text, appearance);
  const previous = prev !== undefined ? applyTextAppearance(prev, appearance) : undefined;
  const [stable, added] = splitRevision(previous, next, isFinal);
  return (
    <span className={className}>
      {stable}
      {added ? (
        <span className="rounded-xs bg-accent-soft transition-colors duration-150">{added}</span>
      ) : null}
      {!isFinal && showCursor ? (
        <span aria-hidden="true" className="ml-0.5 inline-block animate-pulse text-accent">
          ▌
        </span>
      ) : null}
    </span>
  );
}
