type TopicControlProps = {
  currentTopic: string;
  disabled?: boolean;
  onNextTopic: () => void;
};

export function TopicControl({ currentTopic, disabled = false, onNextTopic }: TopicControlProps) {
  return (
    <section className="rounded-3xl border border-[var(--line)] bg-white p-5 shadow-sm md:p-7" aria-labelledby="elder-topic-title">
      <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">CURRENT TOPIC</p>
      <h2 id="elder-topic-title" className="mt-3 text-2xl font-black leading-tight md:text-4xl">
        {currentTopic}
      </h2>
      <button
        className="mt-5 min-h-14 w-full rounded-2xl border border-[var(--line)] bg-[var(--accent-soft)] px-6 py-4 text-xl font-black text-[var(--accent)] transition focus-visible:outline focus-visible:outline-4 focus-visible:outline-offset-2 focus-visible:outline-[var(--accent)] disabled:cursor-not-allowed disabled:opacity-55"
        disabled={disabled}
        onClick={onNextTopic}
        type="button"
      >
        换个话题
      </button>
    </section>
  );
}
