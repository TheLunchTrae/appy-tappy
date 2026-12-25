/** Why something failed, which a screen reader reads out as it shows, or nothing while `text` is null. */
export function Problem({ text }: { readonly text: string | null }) {
  return text === null ? null : (
    <p className="warn" role="alert">
      {text}
    </p>
  );
}
