import { consentScopeCatalog, missingRequiredConsentLabels } from "../consent/consent-wizard-model.ts";
import type { ConsentConfirmation } from "../consent/consent-wizard-model.ts";
import type { ResearchCondition } from "./research-condition-model.ts";

export type PreflightCheckId =
  | "microphone"
  | "trial_recording"
  | "disk_space"
  | "fact_ledger"
  | "dpapi_key"
  | "asr"
  | "model"
  | "memory"
  | "network";

export type PreflightStatus = "pass" | "fail" | "unchecked";

export type LaunchMode = "blocked" | "ready" | "manual_degraded";

export type LaunchGateInput = {
  subjectId: string;
  consentConfirmation: ConsentConfirmation | null;
  condition: ResearchCondition | null;
  draftConsentScopes?: string[];
  checks: Record<PreflightCheckId, PreflightStatus>;
};

export type LaunchGateResult = {
  canLaunch: boolean;
  mode: LaunchMode;
  blockers: string[];
  degradationReasons: string[];
};

export type SessionLaunchPlan = {
  sessionId: string;
  pairingCodePath: string;
  pairingRequest: CreatePairingCodeRequest;
  elderUrl: string;
  liveUrl: string;
};

export type CreatePairingCodeRequest = {
  condition_version: string;
  consent_version: string;
  launch_mode: LaunchMode;
  subject_id: string;
};

export type BuildSessionLaunchPlanInput = {
  subjectId: string;
  consentConfirmation: ConsentConfirmation;
  condition: ResearchCondition;
  now?: () => Date;
};

type PreflightDefinition = {
  id: PreflightCheckId;
  label: string;
  failureText: string;
  gate: "hard" | "degradable";
};

export const preflightCatalog: PreflightDefinition[] = [
  {
    id: "microphone",
    label: "麦克风权限",
    failureText: "麦克风权限不可用",
    gate: "hard",
  },
  {
    id: "trial_recording",
    label: "试录回放",
    failureText: "试录回放失败",
    gate: "hard",
  },
  {
    id: "disk_space",
    label: "磁盘空间",
    failureText: "磁盘空间不足",
    gate: "hard",
  },
  {
    id: "fact_ledger",
    label: "事实账本",
    failureText: "事实账本不可用",
    gate: "hard",
  },
  {
    id: "dpapi_key",
    label: "DPAPI 密钥",
    failureText: "DPAPI 密钥不可用",
    gate: "hard",
  },
  {
    id: "asr",
    label: "ASR",
    failureText: "ASR 不可用",
    gate: "degradable",
  },
  {
    id: "model",
    label: "模型",
    failureText: "模型不可用",
    gate: "degradable",
  },
  {
    id: "memory",
    label: "Memory",
    failureText: "Memory 不可用",
    gate: "degradable",
  },
  {
    id: "network",
    label: "网络",
    failureText: "网络不可用",
    gate: "degradable",
  },
];

export const defaultPreflightChecks: Record<PreflightCheckId, PreflightStatus> = {
  microphone: "unchecked",
  trial_recording: "unchecked",
  disk_space: "unchecked",
  fact_ledger: "unchecked",
  dpapi_key: "unchecked",
  asr: "unchecked",
  model: "unchecked",
  memory: "unchecked",
  network: "unchecked",
};

export function evaluateLaunchGate({ subjectId, consentConfirmation, condition, checks }: LaunchGateInput): LaunchGateResult {
  const blockers: string[] = [];
  const degradationReasons: string[] = [];
  const confirmedScopes = consentConfirmation?.scopes ?? [];

  if (!consentConfirmation) {
    blockers.push("尚未确认授权范围");
  } else if (consentConfirmation.subjectId !== subjectId) {
    blockers.push("授权不属于当前受试者");
  } else {
    blockers.push(...missingRequiredConsentLabels(confirmedScopes).map((label) => `缺少授权：${label}`));
  }

  if (!condition) {
    blockers.push("研究条件未确认");
  } else if (condition.subjectId !== subjectId) {
    blockers.push("研究条件不属于当前受试者");
  } else if (condition.operatorMode === "supervised_agent" && !confirmedScopes.includes("local_agent_use")) {
    blockers.push(`缺少授权：${scopeLabel("local_agent_use")}`);
  }

  for (const check of preflightCatalog) {
    const status = checks[check.id];
    if (status === "pass") {
      continue;
    }

    if (check.gate === "hard") {
      blockers.push(status === "unchecked" ? `${check.label}未检查` : check.failureText);
    } else {
      if (status === "unchecked") {
        blockers.push(`${check.label}未检查`);
      } else if (status === "fail") {
        degradationReasons.push(check.failureText);
      }
    }
  }

  return {
    canLaunch: blockers.length === 0,
    mode: blockers.length > 0 ? "blocked" : degradationReasons.length > 0 ? "manual_degraded" : "ready",
    blockers,
    degradationReasons,
  };
}

export function buildSessionLaunchPlan({
  subjectId,
  consentConfirmation,
  condition,
  now = () => new Date(),
}: BuildSessionLaunchPlanInput): SessionLaunchPlan {
  if (!subjectId.trim()) {
    throw new Error("subject id is required before launching a session");
  }
  if (consentConfirmation.subjectId !== subjectId) {
    throw new Error("consent confirmation does not belong to the selected subject");
  }
  if (condition.subjectId !== subjectId) {
    throw new Error("research condition does not belong to the selected subject");
  }

  const sessionId = `${safeUrlSegment(subjectId)}-${compactUtcTimestamp(now())}`;
  const encodedSessionId = encodeURIComponent(sessionId);
  const encodedSubjectId = encodeURIComponent(subjectId);

  return {
    sessionId,
    pairingCodePath: `/api/v1/sessions/${encodedSessionId}/pairing-codes`,
    pairingRequest: {
      condition_version: condition.conditionVersion,
      consent_version: consentConfirmation.consentVersion,
      launch_mode: "ready",
      subject_id: subjectId,
    },
    elderUrl: `/elder?session_id=${encodedSessionId}&subject_id=${encodedSubjectId}`,
    liveUrl: `/live?session_id=${encodedSessionId}&subject_id=${encodedSubjectId}`,
  };
}

function scopeLabel(scopeId: string): string {
  return consentScopeCatalog.find((scope) => scope.id === scopeId)?.label ?? scopeId;
}

function safeUrlSegment(value: string): string {
  const normalized = value
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, "-")
    .replace(/-+/g, "-")
    .replace(/^-|-$/g, "");

  return normalized || "subject";
}

function compactUtcTimestamp(value: Date): string {
  const year = value.getUTCFullYear().toString().padStart(4, "0");
  const month = (value.getUTCMonth() + 1).toString().padStart(2, "0");
  const day = value.getUTCDate().toString().padStart(2, "0");
  const hours = value.getUTCHours().toString().padStart(2, "0");
  const minutes = value.getUTCMinutes().toString().padStart(2, "0");
  const seconds = value.getUTCSeconds().toString().padStart(2, "0");

  return `${year}${month}${day}${hours}${minutes}${seconds}`;
}
