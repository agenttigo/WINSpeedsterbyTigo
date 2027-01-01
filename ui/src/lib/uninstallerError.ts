import type { Dict } from "./i18n";

const UNINST_STATUS_RE = /^(?:Uninstaller|msiexec) exited with status (-?\d+)\.?$/i;

export function formatUninstallerError(raw: unknown, dict: Dict): string {
  const message = String(raw).trim();
  const match = message.match(UNINST_STATUS_RE);
  if (!match) {
    return message;
  }
  const code = Number(match[1]);
  if (!Number.isSafeInteger(code)) {
    return message;
  }

  let explanation: string;
  switch (code) {
    case 1602:
    case 1223:
      explanation = dict.optUninstErrCancelled;
      break;
    case 1603:
      explanation = dict.optUninstErrBusyOrLocked;
      break;
    case 1605:
      explanation = dict.optUninstErrAlreadyRemoved;
      break;
    case 1618:
      explanation = dict.optUninstErrAnotherInstall;
      break;
    case 1619:
    case 1620:
      explanation = dict.optUninstErrMissingPackage;
      break;
    case 19:
    case 20:
      explanation = dict.optUninstErrChromiumOrPartial;
      break;
    case 11111:
      explanation = dict.optUninstErrVendorCustom;
      break;
    default:
      explanation = dict.optUninstErrGeneric(code);
      return explanation;
  }

  return `${explanation} (${dict.optUninstErrCodeLabel}: ${code})`;
}
