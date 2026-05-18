"use client";

import { Pause, Play, Square, SwitchCamera } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { usePollingResource } from "@/hooks/use-polling-resource";
import { apiRequest } from "@/lib/api";
import type { Interaction, Subject } from "@/lib/types";

type RecorderState = "idle" | "recording" | "paused" | "uploading";

function formatTimer(totalSeconds: number) {
  const minutes = Math.floor(totalSeconds / 60)
    .toString()
    .padStart(2, "0");
  const seconds = Math.floor(totalSeconds % 60)
    .toString()
    .padStart(2, "0");
  return `${minutes}:${seconds}`;
}

function formatTime(value: string | null) {
  if (!value) {
    return "刚刚";
  }

  return new Date(value).toLocaleTimeString("zh-CN", {
    hour: "2-digit",
    minute: "2-digit",
  });
}

export default function ElderPage() {
  const activeResource = usePollingResource<{ subject: Subject }>("/api/subjects/active", 2000);
  const activeSubject = activeResource.data?.subject ?? null;
  const feedResource = usePollingResource<{ items: Interaction[] }>(
    activeSubject ? `/api/subjects/${activeSubject.id}/feed?limit=30` : null,
    2000,
  );

  const [recorderState, setRecorderState] = useState<RecorderState>("idle");
  const [seconds, setSeconds] = useState(0);
  const [statusMessage, setStatusMessage] = useState("系统待命中");
  const recorderRef = useRef<MediaRecorder | null>(null);
  const streamRef = useRef<MediaStream | null>(null);
  const timerRef = useRef<number | null>(null);
  const spokenPromptIdRef = useRef<number | null>(null);
  const sessionIdRef = useRef<string | null>(null);
  const nextChunkIndexRef = useRef(0);
  const pendingChunkUploadsRef = useRef<Promise<void>[]>([]);
  const pendingChunkBlobsRef = useRef<Map<number, Blob>>(new Map());
  const uploadFailureRef = useRef<string | null>(null);
  const chunkSecondsRef = useRef(20);
  const audioFilenameRef = useRef("hippoark-recording.webm");
  const audioMimeRef = useRef("audio/webm");

  const feed = feedResource.data?.items ?? [];
  const latestPrompt =
    feed.find((item) => item.kind === "prompt" && (item.speaker === "ai" || item.speaker === "system")) ?? null;
  const elderItems = feed.filter((item) => item.speaker === "elder" && item.transcript);
  const totalCharacters = elderItems.reduce((sum, item) => sum + (item.transcript?.length ?? 0), 0);
  const depthStage = totalCharacters > 2400 ? 2 : totalCharacters > 900 ? 1 : 0;
  const bottleFill = Math.min(0.9, Math.max(0.16, totalCharacters / 3200));
  const bottlePercent = Math.round(bottleFill * 100);

  const depthScale = [
    {
      label: "基础层",
      description: "先说清人物、地点与发生了什么。",
      stage: 0,
      color: "bg-emerald-500",
    },
    {
      label: "核心层",
      description: "逐步进入经验、情绪与判断方式。",
      stage: 1,
      color: "bg-amber-500",
    },
    {
      label: "丰厚层",
      description: "沉淀出可以传下去的人生箴言与技艺逻辑。",
      stage: 2,
      color: "bg-rose-500",
    },
  ];

  useEffect(() => {
    if (latestPrompt && latestPrompt.id !== spokenPromptIdRef.current && "speechSynthesis" in window) {
      window.speechSynthesis.cancel();
      const utterance = new SpeechSynthesisUtterance(latestPrompt.transcript ?? "");
      utterance.lang = "zh-CN";
      utterance.rate = 0.9;
      utterance.pitch = 1;
      window.speechSynthesis.speak(utterance);
      spokenPromptIdRef.current = latestPrompt.id;
    }
  }, [latestPrompt]);

  useEffect(() => {
    if (recorderState !== "recording") {
      if (timerRef.current) {
        window.clearInterval(timerRef.current);
        timerRef.current = null;
      }
      return;
    }

    timerRef.current = window.setInterval(() => {
      setSeconds((current) => current + 1);
    }, 1000);

    return () => {
      if (timerRef.current) {
        window.clearInterval(timerRef.current);
        timerRef.current = null;
      }
    };
  }, [recorderState]);

  useEffect(() => {
    return () => {
      streamRef.current?.getTracks().forEach((track) => track.stop());
      if (timerRef.current) {
        window.clearInterval(timerRef.current);
      }
    };
  }, []);

  async function createRecordingSession(filename: string, mimeType: string) {
    if (!activeSubject) {
      return;
    }

    const response = await apiRequest<{ session: { id: string; chunk_seconds: number } }>(
      `/api/subjects/${activeSubject.id}/recording-sessions`,
      {
        method: "POST",
        body: JSON.stringify({
          audio_filename: filename,
          audio_mime: mimeType,
        }),
      },
    );
    sessionIdRef.current = response.session.id;
    chunkSecondsRef.current = response.session.chunk_seconds || 20;
    nextChunkIndexRef.current = 0;
    pendingChunkUploadsRef.current = [];
    pendingChunkBlobsRef.current = new Map();
    uploadFailureRef.current = null;
    audioFilenameRef.current = filename;
    audioMimeRef.current = mimeType;
  }

  async function uploadChunkWithRetry(chunkIndex: number, chunkBlob: Blob, attempt = 1): Promise<void> {
    if (!activeSubject || !sessionIdRef.current) {
      throw new Error("录音上传会话不存在。");
    }

    const form = new FormData();
    form.append("chunk_index", String(chunkIndex));
    form.append("audio", chunkBlob, `chunk-${chunkIndex}.webm`);

    try {
      await apiRequest(`/api/subjects/${activeSubject.id}/recording-sessions/${sessionIdRef.current}/chunks`, {
        method: "POST",
        body: form,
      });
      pendingChunkBlobsRef.current.delete(chunkIndex);
    } catch (error) {
      if (attempt < 3) {
        await uploadChunkWithRetry(chunkIndex, chunkBlob, attempt + 1);
        return;
      }
      throw error;
    }
  }

  function queueChunkUpload(chunkBlob: Blob) {
    if (!chunkBlob.size) {
      return;
    }

    const chunkIndex = nextChunkIndexRef.current;
    nextChunkIndexRef.current += 1;
    pendingChunkBlobsRef.current.set(chunkIndex, chunkBlob);

    const task = uploadChunkWithRetry(chunkIndex, chunkBlob).catch((error) => {
      uploadFailureRef.current = error instanceof Error ? error.message : "录音分段上传失败";
      throw error;
    });

    pendingChunkUploadsRef.current.push(task);
  }

  async function flushPendingChunks() {
    const pendingTasks = pendingChunkUploadsRef.current;
    pendingChunkUploadsRef.current = [];
    await Promise.allSettled(pendingTasks);

    if (!pendingChunkBlobsRef.current.size) {
      return;
    }

    const entries = Array.from(pendingChunkBlobsRef.current.entries());
    for (const [chunkIndex, blob] of entries) {
      await uploadChunkWithRetry(chunkIndex, blob);
    }
  }

  async function finalizeRecordingSession() {
    if (!activeSubject || !sessionIdRef.current) {
      return;
    }

    setRecorderState("uploading");
    setStatusMessage("正在分段整理录音并等待转录");

    try {
      await flushPendingChunks();
      if (uploadFailureRef.current) {
        throw new Error(uploadFailureRef.current);
      }

      await apiRequest<{ item: Interaction }>(
        `/api/subjects/${activeSubject.id}/recording-sessions/${sessionIdRef.current}/finalize`,
        {
          method: "POST",
          body: JSON.stringify({
            chunk_count: nextChunkIndexRef.current,
            audio_filename: audioFilenameRef.current,
            audio_mime: audioMimeRef.current,
          }),
        },
      );

      setStatusMessage("录音已提交，系统正在同步最新结果");
      setSeconds(0);
      setRecorderState("idle");
      sessionIdRef.current = null;
      nextChunkIndexRef.current = 0;
      pendingChunkBlobsRef.current.clear();
      await feedResource.refresh();
    } catch (error) {
      setStatusMessage(error instanceof Error ? error.message : "录音提交失败");
      setRecorderState("idle");
    }
  }

  async function startRecording() {
    if (!activeSubject) {
      setStatusMessage("当前没有激活的受试者");
      return;
    }
    if (typeof MediaRecorder === "undefined") {
      setStatusMessage("当前浏览器不支持录音，请使用现代浏览器");
      return;
    }

    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      const mimeType = MediaRecorder.isTypeSupported("audio/webm;codecs=opus")
        ? "audio/webm;codecs=opus"
        : "audio/webm";
      const filename = `hippoark-${Date.now()}.webm`;
      await createRecordingSession(filename, mimeType);
      const recorder = new MediaRecorder(stream, { mimeType });

      streamRef.current = stream;
      recorderRef.current = recorder;

      recorder.ondataavailable = (event) => {
        if (event.data.size > 0) {
          queueChunkUpload(event.data);
        }
      };

      recorder.onstop = () => {
        streamRef.current?.getTracks().forEach((track) => track.stop());
        streamRef.current = null;
        void finalizeRecordingSession();
      };

      recorder.start(chunkSecondsRef.current * 1000);
      setSeconds(0);
      setRecorderState("recording");
      setStatusMessage("录音进行中，请自然讲述");
    } catch (error) {
      setStatusMessage(error instanceof Error ? error.message : "无法启动录音");
    }
  }

  function pauseOrResume() {
    const recorder = recorderRef.current;
    if (!recorder) {
      return;
    }

    if (recorder.state === "recording") {
      recorder.pause();
      setRecorderState("paused");
      setStatusMessage("录音已暂停");
      return;
    }

    if (recorder.state === "paused") {
      recorder.resume();
      setRecorderState("recording");
      setStatusMessage("录音已继续");
    }
  }

  function stopRecording() {
    const recorder = recorderRef.current;
    if (!recorder) {
      return;
    }
    recorder.stop();
  }

  async function requestTopicSwitch() {
    if (!activeSubject) {
      return;
    }

    await apiRequest(`/api/subjects/${activeSubject.id}/requests/topic-switch`, { method: "POST" });
    setStatusMessage("已向实验人员端发送换话题请求");
  }

  async function requestHalt() {
    if (!activeSubject) {
      return;
    }

    await apiRequest(`/api/subjects/${activeSubject.id}/requests/halt`, { method: "POST" });
    setStatusMessage("会话已申请停止，等待实验人员处理");
  }

  return (
    <div className="min-h-screen bg-[var(--warm-bg)] px-4 py-4 text-[var(--ink)] md:px-8 md:py-8">
      <main className="mx-auto grid min-h-[calc(100vh-2rem)] max-w-[1680px] grid-cols-12 gap-5 md:gap-6">
        <section className="col-span-12 rounded-[2rem] bg-[#f8f0dc] p-6 md:p-8 lg:col-span-7">
          <div className="flex flex-wrap items-center gap-3">
            <span className="h-3 w-3 rounded-full bg-emerald-600" />
            <p className="font-data text-sm tracking-[0.22em] text-black/65">HIPPOARK VOICE SESSION</p>
          </div>

          <h1 className="cjk-display mt-6 text-[3.6rem] font-black md:text-[5rem]">海马体方舟</h1>

          <div className="mt-8 overflow-hidden rounded-[1.8rem] bg-[#161616] px-5 py-6 text-[#f7f1e7] shadow-[inset_0_1px_0_rgba(255,255,255,0.04)]">
            <div className="rounded-[1.5rem] bg-white/8 px-5 py-5">
              <p className="font-data text-sm tracking-[0.2em] text-[#f7f1e7]/65">当前提示</p>
              <div className="cjk-display mt-4 text-[2.25rem] font-black leading-[1.36] text-[#fff9ef] md:text-[3.3rem]">
                {latestPrompt?.transcript ?? "您想从哪一段回忆开始都可以，我会在这里陪您慢慢听。"}
              </div>
            </div>

            <div className="mt-6 flex h-24 items-end gap-2 overflow-hidden rounded-[1.4rem] bg-white/4 px-4 py-4">
              {Array.from({ length: 28 }).map((_, index) => (
                <span
                  key={index}
                  className={`w-2 origin-bottom rounded-full bg-[#f7f1e7] ${
                    recorderState === "recording" ? "" : "opacity-35"
                  }`}
                  style={{
                    height: `${18 + ((index * 17) % 66)}px`,
                    animation:
                      recorderState === "recording"
                        ? `waveform-rise ${0.72 + (index % 5) * 0.14}s ease-in-out infinite`
                        : "none",
                    animationDelay: `${index * 0.03}s`,
                  }}
                />
              ))}
            </div>

            <div className="mt-6 border-t border-white/10 pt-5">
              <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
                <button
                  onClick={requestTopicSwitch}
                  className="flex min-h-[76px] items-center justify-center gap-3 rounded-[1.4rem] bg-white/90 px-5 py-4 text-xl font-semibold text-black transition hover:scale-[1.01]"
                >
                  <SwitchCamera className="h-7 w-7" />
                  换个话题
                </button>

                {recorderState === "idle" && (
                  <button
                    onClick={startRecording}
                    className="flex min-h-[76px] items-center justify-center gap-3 rounded-[1.4rem] bg-emerald-400 px-5 py-4 text-xl font-semibold text-black transition hover:scale-[1.01]"
                  >
                    <Play className="h-7 w-7" />
                    开始录音
                  </button>
                )}

                {(recorderState === "recording" || recorderState === "paused") && (
                  <>
                    <button
                      onClick={pauseOrResume}
                      className="flex min-h-[76px] items-center justify-center gap-3 rounded-[1.4rem] bg-amber-300 px-5 py-4 text-xl font-semibold text-black transition hover:scale-[1.01]"
                    >
                      <Pause className="h-7 w-7" />
                      {recorderState === "recording" ? "暂停录音" : "继续录音"}
                    </button>
                    <button
                      onClick={stopRecording}
                      className="flex min-h-[76px] items-center justify-center gap-3 rounded-[1.4rem] bg-sky-300 px-5 py-4 text-xl font-semibold text-black transition hover:scale-[1.01]"
                    >
                      <Square className="h-7 w-7" />
                      结束并上传
                    </button>
                  </>
                )}

                <button
                  onClick={requestHalt}
                  className="flex min-h-[76px] items-center justify-center gap-3 rounded-[1.4rem] bg-rose-500 px-5 py-4 text-xl font-semibold text-white transition hover:scale-[1.01]"
                >
                  <Square className="h-7 w-7" />
                  安全停止
                </button>
              </div>
            </div>
          </div>
        </section>

        <section className="col-span-12 rounded-[2rem] bg-[#d9ecff] p-6 md:p-8 lg:col-span-5">
          <p className="font-data text-sm tracking-[0.22em] text-black/65">系统状态</p>
          <p className="mt-5 text-lg leading-8 text-black/78">
            当前受试者：{activeSubject ? `${activeSubject.code} · ${activeSubject.display_name}` : "等待研究端激活"}
          </p>
          <p className="mt-3 text-lg leading-8 text-black/78">{statusMessage}</p>
          <p className="mt-3 text-base leading-8 text-black/56">
            已沉淀文本 {totalCharacters} 字，系统会根据叙事深度缓慢更新右侧可视化进度。
          </p>

          <div className="mt-8 rounded-[1.8rem] bg-white/65 px-5 py-6">
            <p className="font-data text-sm tracking-[0.2em] text-black/55">会话计时</p>
            <div className="mt-4 whitespace-nowrap font-data text-[4.8rem] font-semibold leading-none tracking-[-0.08em] text-black md:text-[6rem]">
              {formatTimer(seconds)}
            </div>
            <p className="mt-4 text-base leading-8 text-black/56">节奏不用着急，想停一下或者慢一点都可以。</p>
          </div>
        </section>

        <section className="col-span-12 rounded-[2rem] bg-[#e6f4e8] p-6 md:p-8 lg:col-span-4">
          <p className="font-data text-sm tracking-[0.22em] text-black/65">记忆水位</p>
          <div className="mt-6 flex flex-col items-center gap-5 md:flex-row md:items-end md:gap-8 lg:flex-col lg:items-center">
            <div className="relative h-[22rem] w-[10rem] shrink-0">
              <div className="absolute left-1/2 top-0 h-14 w-14 -translate-x-1/2 rounded-t-[1.7rem] border-[4px] border-black/80 border-b-0 bg-[#f8fffa]" />
              <div className="absolute left-1/2 top-10 h-[18rem] w-full -translate-x-1/2 overflow-hidden rounded-[3rem] border-[4px] border-black/80 bg-[#f8fffa]">
                <div
                  className="absolute inset-x-0 bottom-0 bg-[linear-gradient(180deg,rgba(33,150,83,0.28),rgba(10,128,77,0.78))] transition-[height] duration-700 ease-out"
                  style={{ height: `${bottleFill * 100}%` }}
                >
                  <div className="absolute -top-4 left-[-8%] h-8 w-[116%] rounded-[50%] bg-white/35 bottle-wave-1" />
                  <div className="absolute -top-5 left-[-4%] h-8 w-[118%] rounded-[50%] bg-white/20 bottle-wave-2" />
                  <span className="absolute bottom-14 left-6 h-3 w-3 rounded-full bg-white/35 bottle-bubble-1" />
                  <span className="absolute bottom-24 right-7 h-2.5 w-2.5 rounded-full bg-white/28 bottle-bubble-2" />
                  <span className="absolute bottom-9 right-10 h-3.5 w-3.5 rounded-full bg-white/24 bottle-bubble-3" />
                </div>
              </div>
            </div>

            <div className="w-full">
              <p className="font-data text-sm tracking-[0.2em] text-black/55">当前汇聚度</p>
              <p className="mt-2 text-4xl font-black tracking-[-0.04em] text-black">{bottlePercent}%</p>
              <p className="mt-3 text-base leading-8 text-black/58">
                说得越具体，瓶中的记忆就会越满，系统会把它慢慢整理成更清晰的经验脉络。
              </p>
            </div>
          </div>
        </section>

        <section className="col-span-12 rounded-[2rem] bg-[#fff1d9] p-6 md:p-8 lg:col-span-4">
          <p className="font-data text-sm tracking-[0.22em] text-black/65">讲述深度</p>
          <div className="mt-6 space-y-4">
            {depthScale.map((item) => {
              const active = item.stage === depthStage;
              return (
                <div
                  key={item.label}
                  className={`rounded-[1.5rem] border-2 px-5 py-4 transition ${
                    active ? "border-black bg-white/75" : "border-black/10 bg-white/40"
                  }`}
                >
                  <div className="flex items-center gap-3">
                    <span
                      className={`h-4 w-4 rounded-full ${active ? item.color : "bg-black/15"}`}
                    />
                    <p
                      className={`font-data text-sm tracking-[0.2em] ${
                        active ? "text-black" : "text-black/45"
                      }`}
                    >
                      {item.label}
                    </p>
                  </div>
                  <p className={`mt-3 text-base leading-8 ${active ? "text-black/78" : "text-black/48"}`}>
                    {item.description}
                  </p>
                </div>
              );
            })}
          </div>
        </section>

        <section className="col-span-12 rounded-[2rem] bg-[#fff6f2] p-6 md:p-8 lg:col-span-4">
          <p className="font-data text-sm tracking-[0.22em] text-black/65">最近片段</p>
          <div className="mt-6 space-y-4">
            {elderItems.slice(0, 4).map((item) => (
              <article key={item.id} className="rounded-[1.4rem] bg-white/80 px-5 py-4">
                <p className="font-data text-xs tracking-[0.2em] text-black/42">{formatTime(item.created_at)}</p>
                <p className="mt-3 text-base leading-8 text-black/72">{item.transcript}</p>
              </article>
            ))}
          </div>
        </section>

      </main>

      <style jsx>{`
        @keyframes bottle-wave {
          0% {
            transform: translateX(-10px);
          }
          50% {
            transform: translateX(12px);
          }
          100% {
            transform: translateX(-10px);
          }
        }

        @keyframes bottle-bubble {
          0% {
            transform: translateY(0px);
            opacity: 0;
          }
          20% {
            opacity: 0.8;
          }
          100% {
            transform: translateY(-54px);
            opacity: 0;
          }
        }

        .bottle-wave-1 {
          animation: bottle-wave 6s linear infinite;
        }

        .bottle-wave-2 {
          animation: bottle-wave 8s linear infinite reverse;
        }

        .bottle-bubble-1 {
          animation: bottle-bubble 5.5s ease-in-out infinite;
        }

        .bottle-bubble-2 {
          animation: bottle-bubble 6.6s ease-in-out infinite 1s;
        }

        .bottle-bubble-3 {
          animation: bottle-bubble 5.9s ease-in-out infinite 0.6s;
        }
      `}</style>
    </div>
  );
}
