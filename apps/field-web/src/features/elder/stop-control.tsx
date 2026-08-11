import { ElderRecordingStatus } from "./recording-controller.ts";

type StopControlProps = {
  isBusy?: boolean;
  onPause: () => void;
  onResume: () => void;
  onStart: () => void;
  onStop: () => void;
  status: ElderRecordingStatus;
};

const baseButtonClass =
  "min-h-14 rounded-2xl px-6 py-4 text-xl font-black transition focus-visible:outline focus-visible:outline-4 focus-visible:outline-offset-2 focus-visible:outline-[var(--accent)] disabled:cursor-not-allowed disabled:opacity-55";

export function StopControl({ isBusy = false, onPause, onResume, onStart, onStop, status }: StopControlProps) {
  const isStopped = status === "stopped";

  return (
    <div className="grid gap-3 sm:grid-cols-2" aria-label="访谈控制">
      {status === "recording" ? (
        <button
          className={`${baseButtonClass} border border-[var(--line)] bg-white text-[var(--ink)]`}
          disabled={isBusy || isStopped}
          onClick={onPause}
          type="button"
        >
          暂停访谈
        </button>
      ) : status === "paused" ? (
        <button
          className={`${baseButtonClass} bg-[var(--accent)] text-white`}
          disabled={isBusy || isStopped}
          onClick={onResume}
          type="button"
        >
          继续访谈
        </button>
      ) : (
        <button
          className={`${baseButtonClass} bg-[var(--accent)] text-white`}
          disabled={isBusy || isStopped}
          onClick={onStart}
          type="button"
        >
          开始访谈
        </button>
      )}
      <button
        className={`${baseButtonClass} border border-red-200 bg-red-50 text-red-900`}
        disabled={isBusy || isStopped}
        onClick={onStop}
        type="button"
      >
        停止访谈
      </button>
    </div>
  );
}
