"use client";

import { useMemo, useRef, useState } from "react";

import { createChunkUploader, QueuedRecordingChunk } from "./chunk-uploader.ts";
import {
  createLocalStopIntentStore,
  ElderRecordingStatus,
  ElderStopApi,
  stopElderCollection,
  StopSyncStatus,
} from "./recording-controller.ts";
import { PositiveFeedback, PositiveFeedbackEvent } from "./positive-feedback";
import { StopControl } from "./stop-control";
import { TopicControl } from "./topic-control";

type ElderSessionProps = {
  displayName?: string;
  feedbackEvent?: PositiveFeedbackEvent | null;
  sessionId?: string;
  subjectId?: string;
  topics?: string[];
};

type BrowserMediaRecorder = MediaRecorder & {
  ondataavailable: ((event: BlobEvent) => void) | null;
};

const defaultTopics = ["小时候家里最常吃的一道菜", "第一次独自出远门的经历", "记忆里最热闹的一次节日"];

export function ElderSession({
  displayName = "王阿姨",
  feedbackEvent = {
    id: "feedback-demo-001",
    message: "您讲得很清楚，这些生活细节对研究很有帮助。我们不着急，慢慢说。",
    occurredAt: "2026-08-11 10:00",
    policyVersion: "positive-feedback-v1",
    source: "researcher",
  },
  sessionId = "session-demo-elder",
  subjectId = "subject-demo-a",
  topics = defaultTopics,
}: ElderSessionProps) {
  const [status, setStatus] = useState<ElderRecordingStatus>("idle");
  const [statusText, setStatusText] = useState("准备开始访谈");
  const [stopSyncStatus, setStopSyncStatus] = useState<StopSyncStatus>("idle");
  const [lastError, setLastError] = useState<string | null>(null);
  const [topicIndex, setTopicIndex] = useState(0);
  const recorderRef = useRef<BrowserMediaRecorder | null>(null);
  const streamRef = useRef<MediaStream | null>(null);
  const uploader = useMemo(() => createChunkUploader({ sessionId, subjectId }), [sessionId, subjectId]);

  const currentTopic = topics[topicIndex] ?? "聊聊您今天想起的一件小事";
  const isBusy = status === "uploading";
  const statusPillText = status === "stopped" ? "本机已停止" : statusText;

  async function startRecording() {
    if (status === "recording" || status === "stopped") {
      return;
    }

    setLastError(null);

    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      const recorder = new MediaRecorder(stream, { mimeType: pickSupportedMimeType() }) as BrowserMediaRecorder;

      recorder.ondataavailable = (event) => {
        if (!event.data || event.data.size === 0) {
          return;
        }

        void uploader.queueChunk(event.data).then(() => uploader.flushPending(sendChunkToFieldServer));
      };

      recorder.start(10_000);
      recorderRef.current = recorder;
      streamRef.current = stream;
      setStatus("recording");
      setStatusText("正在录音");
      setStopSyncStatus("idle");
    } catch (error) {
      setLastError(error instanceof Error ? error.message : "录音设备启动失败");
      setStatusText("录音设备不可用，请联系研究员");
    }
  }

  function pauseRecording() {
    const recorder = recorderRef.current;
    if (!recorder || recorder.state !== "recording") {
      return;
    }

    recorder.pause();
    setStatus("paused");
    setStatusText("访谈已暂停");
  }

  function resumeRecording() {
    const recorder = recorderRef.current;
    if (!recorder || recorder.state !== "paused") {
      return;
    }

    recorder.resume();
    setStatus("recording");
    setStatusText("正在录音");
  }

  async function stopRecording() {
    if (status === "stopped") {
      return;
    }

    setLastError(null);

    const result = await stopElderCollection({
      api: createFieldStopApi(),
      recorder: {
        async stop() {
          const recorder = recorderRef.current;

          if (recorder && recorder.state !== "inactive") {
            recorder.stop();
          }

          streamRef.current?.getTracks().forEach((track) => track.stop());
          recorderRef.current = null;
          streamRef.current = null;
        },
      },
      sessionId,
      stopStore: createLocalStopIntentStore(),
      subjectId,
      tts: createBrowserTts(),
    });

    setStatus(result.state.recordingStatus);
    setStatusText(result.state.statusText);
    setStopSyncStatus(result.state.stopSyncStatus);

    void result.sync.then((syncResult) => {
      if (syncResult.ok) {
        setStopSyncStatus("synced");
        return;
      }

      setStopSyncStatus("failed");
      setLastError(syncResult.error);
    });
  }

  function goToNextTopic() {
    setTopicIndex((current) => (current + 1) % Math.max(topics.length, 1));
  }

  return (
    <main className="mx-auto grid max-w-5xl gap-5 px-5 py-6 md:px-8 md:py-10">
      <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-8">
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">ELDER COLLECTION</p>
        <div className="mt-4 grid gap-4 md:grid-cols-[1fr_auto] md:items-end">
          <div>
            <p className="text-xl leading-8 text-[var(--muted)]">当前称呼</p>
            <h1 className="text-4xl font-black tracking-[-0.04em] md:text-6xl">{displayName}</h1>
          </div>
          <div className="rounded-2xl border border-[var(--line)] bg-[var(--accent-soft)] px-5 py-4 text-xl font-black">
            {statusPillText}
          </div>
        </div>
      </section>

      <TopicControl currentTopic={currentTopic} disabled={status === "stopped"} onNextTopic={goToNextTopic} />

      <section className="rounded-3xl border border-[var(--line)] bg-[var(--panel)] p-5 shadow-sm md:p-7">
        <p className="mb-4 text-xl leading-8 text-[var(--muted)]">
          您可以随时暂停、继续或停止。停止会先在本机生效，再等待研究员端同步。
        </p>
        <StopControl
          isBusy={isBusy}
          onPause={pauseRecording}
          onResume={resumeRecording}
          onStart={() => void startRecording()}
          onStop={() => void stopRecording()}
          status={status}
        />
        <div className="mt-5 grid gap-2 text-xl leading-8" role="status">
          <p>{statusText}</p>
          {stopSyncStatus === "pending" || stopSyncStatus === "failed" ? <p>停止事件待同步</p> : null}
          {stopSyncStatus === "synced" ? <p>停止事件已同步</p> : null}
          {lastError ? <p className="text-base leading-6 text-[var(--warning)]">提示：{lastError}</p> : null}
        </div>
      </section>

      <PositiveFeedback event={feedbackEvent} />
    </main>
  );
}

function pickSupportedMimeType() {
  const candidates = ["audio/webm;codecs=opus", "audio/webm", ""];

  return candidates.find((candidate) => !candidate || MediaRecorder.isTypeSupported(candidate)) || undefined;
}

function createBrowserTts() {
  return {
    cancel() {
      window.speechSynthesis?.cancel();
    },
  };
}

function createFieldStopApi(): ElderStopApi {
  return {
    async notifyStop(intent) {
      const response = await fetch(`/api/v1/elder/sessions/${intent.sessionId}/stop`, {
        body: JSON.stringify(intent),
        credentials: "include",
        headers: {
          "content-type": "application/json",
        },
        method: "POST",
      });

      if (!response.ok) {
        throw new Error("停止事件暂未同步到 Field Server");
      }
    },
  };
}

async function sendChunkToFieldServer(chunk: QueuedRecordingChunk) {
  const body = new FormData();
  body.append("audio", chunk.blob, `chunk-${chunk.index}.webm`);
  body.append(
    "manifest",
    JSON.stringify({
      createdAt: chunk.createdAt,
      index: chunk.index,
      mimeType: chunk.mimeType,
      sessionId: chunk.sessionId,
      sha256: chunk.sha256,
      size: chunk.size,
      subjectId: chunk.subjectId,
    }),
  );

  const response = await fetch(`/api/v1/elder/sessions/${chunk.sessionId}/chunks`, {
    body,
    credentials: "include",
    method: "POST",
  });

  if (!response.ok) {
    throw new Error("录音分块暂未同步到 Field Server");
  }

  return (await response.json()) as { committed: boolean; committedAt?: string; index: number; sha256: string };
}
