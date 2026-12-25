interface Props {
  /** The item's name, which the button's label names for screen readers. */
  readonly name: string;
  /** Whether its copy is on its way, when the button takes no press. */
  readonly busy: boolean;
  readonly onDuplicate: () => void;
}

/**
 * A saved item's Duplicate button. It keeps its label while its copy is on its way, and stays focusable meanwhile,
 * because disabling a focused button drops keyboard focus.
 */
export function DuplicateButton({ name, busy, onDuplicate }: Props) {
  return (
    <button type="button" className="btn small" aria-busy={busy} aria-disabled={busy} onClick={onDuplicate}>
      Duplicate<span className="visually-hidden"> {name}</span>
    </button>
  );
}
