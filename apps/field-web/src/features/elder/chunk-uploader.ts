export type ChunkUploadStatus = "pending" | "committed" | "failed";

export type QueuedRecordingChunk = {
  blob: Blob;
  committedAt?: string;
  createdAt: string;
  index: number;
  lastError?: string;
  mimeType: string;
  sessionId: string;
  sha256: string;
  size: number;
  status: ChunkUploadStatus;
  subjectId: string;
};

export type ChunkCommitAck = {
  committed: boolean;
  committedAt?: string;
  index: number;
  sha256: string;
};

export type ChunkUploadSender = (chunk: QueuedRecordingChunk) => Promise<ChunkCommitAck>;

export type ChunkFlushResult = {
  committed: number;
  failed: number;
  pending: number;
};

export type ChunkUploader = {
  flushPending: (sender: ChunkUploadSender) => Promise<ChunkFlushResult>;
  getCommittedChunks: () => QueuedRecordingChunk[];
  getPendingChunks: () => QueuedRecordingChunk[];
  queueChunk: (blob: Blob) => Promise<QueuedRecordingChunk>;
};

export type CreateChunkUploaderOptions = {
  now?: () => Date;
  sessionId: string;
  subjectId: string;
};

export function createChunkUploader({
  now = () => new Date(),
  sessionId,
  subjectId,
}: CreateChunkUploaderOptions): ChunkUploader {
  const chunks = new Map<number, QueuedRecordingChunk>();
  let nextIndex = 0;

  function getPendingChunks() {
    return Array.from(chunks.values()).filter((chunk) => chunk.status !== "committed");
  }

  return {
    async flushPending(sender) {
      let committed = 0;
      let failed = 0;

      for (const chunk of getPendingChunks()) {
        try {
          const ack = await sender(chunk);
          assertCommitAck(chunk, ack);
          chunks.set(chunk.index, {
            ...chunk,
            committedAt: ack.committedAt ?? now().toISOString(),
            lastError: undefined,
            status: "committed",
          });
          chunks.delete(chunk.index);
          committed += 1;
        } catch (error) {
          chunks.set(chunk.index, {
            ...chunk,
            lastError: error instanceof Error ? error.message : "录音分块上传失败",
            status: "failed",
          });
          failed += 1;
        }
      }

      return {
        committed,
        failed,
        pending: getPendingChunks().length,
      };
    },
    getCommittedChunks() {
      return Array.from(chunks.values()).filter((chunk) => chunk.status === "committed");
    },
    getPendingChunks,
    async queueChunk(blob) {
      const index = nextIndex;
      nextIndex += 1;

      const chunk: QueuedRecordingChunk = {
        blob,
        createdAt: now().toISOString(),
        index,
        mimeType: blob.type || "application/octet-stream",
        sessionId,
        sha256: await sha256Blob(blob),
        size: blob.size,
        status: "pending",
        subjectId,
      };

      chunks.set(index, chunk);
      return chunk;
    },
  };
}

export async function sha256Blob(blob: Blob): Promise<string> {
  const subtle = globalThis.crypto?.subtle;
  if (!subtle) {
    throw new Error("当前环境不支持 SHA-256 计算");
  }

  const digest = await subtle.digest("SHA-256", await blob.arrayBuffer());
  return Array.from(new Uint8Array(digest))
    .map((byte) => byte.toString(16).padStart(2, "0"))
    .join("");
}

function assertCommitAck(chunk: QueuedRecordingChunk, ack: ChunkCommitAck) {
  if (!ack.committed) {
    throw new Error("服务端未确认录音分块提交");
  }

  if (ack.index !== chunk.index) {
    throw new Error("服务端分块序号与本地记录不一致");
  }

  if (ack.sha256 !== chunk.sha256) {
    throw new Error("服务端分块哈希与本地记录不一致");
  }
}
