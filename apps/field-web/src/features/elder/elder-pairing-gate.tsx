"use client";

import { FormEvent, ReactNode, useEffect, useMemo, useState } from "react";

import { fieldRequest } from "@/lib/request";

import { canSubmitPairing, pairingMessage, type PairingGateStatus } from "./elder-pairing-gate-model.ts";

export type ElderPairingGateApi = {
  exchangePairingCode(pairingCode: string): Promise<void>;
  readStatus(sessionId: string): Promise<{ paired: boolean; session_id: string }>;
};

export function ElderPairingGate({
  api,
  children,
  sessionId,
}: {
  api?: ElderPairingGateApi;
  children: ReactNode;
  sessionId: string;
}) {
  const pairingApi = useMemo(() => api ?? createFieldPairingApi(), [api]);
  const [status, setStatus] = useState<PairingGateStatus>("checking");
  const [pairingCode, setPairingCode] = useState("");
  const [message, setMessage] = useState(pairingMessage("checking"));

  useEffect(() => {
    let cancelled = false;
    void pairingApi
      .readStatus(sessionId)
      .then((result) => {
        if (cancelled) {
          return;
        }
        if (result.paired && result.session_id === sessionId) {
          setStatus("paired");
          setMessage(pairingMessage("paired"));
          return;
        }
        setStatus("needs_code");
        setMessage(pairingMessage("needs_code"));
      })
      .catch(() => {
        if (cancelled) {
          return;
        }
        setStatus("needs_code");
        setMessage(pairingMessage("needs_code"));
      });
    return () => {
      cancelled = true;
    };
  }, [pairingApi, sessionId]);

  async function submitPairing(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!canSubmitPairing(status, pairingCode)) {
      return;
    }
    setStatus("submitting");
    setMessage(pairingMessage("submitting"));
    try {
      await pairingApi.exchangePairingCode(pairingCode.trim());
      setStatus("paired");
      setMessage(pairingMessage("paired"));
    } catch (error) {
      setStatus("needs_code");
      setMessage(error instanceof Error ? error.message : "配对失败，请核对配对码");
    }
  }

  if (status === "paired") {
    return <>{children}</>;
  }

  return (
    <main className="mx-auto grid max-w-3xl gap-5 px-5 py-8 md:px-8 md:py-14">
      <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-6 shadow-sm md:p-8">
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">ELDER PAIRING</p>
        <h1 className="mt-3 text-4xl font-black tracking-[-0.05em]">连接访谈会话</h1>
        <p className="mt-4 text-lg leading-8 text-[var(--muted)]">{message}</p>
        <form className="mt-6 grid gap-4" onSubmit={(event) => void submitPairing(event)}>
          <label className="grid gap-2 text-sm font-semibold">
            老人端配对码
            <input
              aria-label="老人端配对码"
              className="rounded-2xl border border-[var(--line)] bg-white px-4 py-3 text-lg"
              disabled={status === "checking" || status === "submitting"}
              onChange={(event) => setPairingCode(event.target.value)}
              value={pairingCode}
            />
          </label>
          <button
            className="rounded-full bg-[var(--accent)] px-5 py-3 text-sm font-semibold text-white disabled:cursor-not-allowed disabled:opacity-50"
            disabled={!canSubmitPairing(status, pairingCode)}
            type="submit"
          >
            {status === "submitting" ? "正在配对" : "确认配对"}
          </button>
        </form>
      </section>
    </main>
  );
}

function createFieldPairingApi(): ElderPairingGateApi {
  return {
    exchangePairingCode(pairingCode) {
      return fieldRequest<void>("/api/v1/elder/pairings/exchange", {
        body: JSON.stringify({ pairing_code: pairingCode }),
        method: "POST",
      });
    },
    readStatus(sessionId) {
      return fieldRequest(`/api/v1/elder/sessions/${encodeURIComponent(sessionId)}/status`);
    },
  };
}
