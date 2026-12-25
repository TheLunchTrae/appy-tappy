/** A warning while AppyTappy's background part does not run, given `runs`, or null while that is not known. */
export function RuntimeWarning({ runs }: { readonly runs: boolean | null }) {
  return runs === false ? (
    <p className="warn" role="status">
      AppyTappy&apos;s background part isn&apos;t running, so no automation runs. It starts each time you sign in to
      Windows while Start AppyTappy when I sign in to Windows is on in Settings. To start it now, open
      appytappy-runtime.exe where AppyTappy is installed, %LOCALAPPDATA%\AppyTappy unless you picked another folder.
    </p>
  ) : null;
}
