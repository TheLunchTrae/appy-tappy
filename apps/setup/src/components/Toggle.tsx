import type { ReactNode } from 'react';

interface Props {
  readonly checked: boolean;
  readonly onChange: (checked: boolean) => void;
  readonly describedBy?: string;
  /** What the switch turns on, which is its label. */
  readonly children: ReactNode;
}

/** A checkbox that shows as a switch, with its label beside it. */
export function Toggle({ checked, onChange, describedBy, children }: Props) {
  return (
    <label className="toggle">
      <input
        type="checkbox"
        className="switch"
        aria-describedby={describedBy}
        checked={checked}
        onChange={(event) => {
          onChange(event.target.checked);
        }}
      />
      {children}
    </label>
  );
}
