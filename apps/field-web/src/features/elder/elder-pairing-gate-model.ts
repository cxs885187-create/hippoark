export type PairingGateStatus = "checking" | "paired" | "needs_code" | "submitting";

export function pairingMessage(status: PairingGateStatus) {
  switch (status) {
    case "checking":
      return "正在检查老人端配对状态";
    case "paired":
      return "老人端已配对";
    case "submitting":
      return "正在配对老人端";
    case "needs_code":
      return "请输入研究员端显示的配对码";
  }
}

export function canSubmitPairing(status: PairingGateStatus, code: string) {
  return status === "needs_code" && code.trim().length > 0;
}
