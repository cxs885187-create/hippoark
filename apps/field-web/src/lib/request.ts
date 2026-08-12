export type ApiRequestOptions = Omit<RequestInit, "credentials"> & {
  requestId?: string;
};

export async function fieldRequest<T>(path: string, options: ApiRequestOptions = {}): Promise<T> {
  const response = await fetch(path, {
    ...options,
    credentials: "include",
    headers: {
      ...(options.body instanceof FormData ? {} : { "Content-Type": "application/json" }),
      ...(options.requestId ? { "X-Request-Id": options.requestId } : {}),
      ...(options.headers ?? {}),
    },
  });

  if (!response.ok) {
    const message = await readErrorMessage(response);
    throw new Error(message);
  }

  if (response.status === 204) {
    return null as T;
  }

  return (await response.json()) as T;
}

async function readErrorMessage(response: Response): Promise<string> {
  const contentType = response.headers.get("content-type") ?? "";
  if (contentType.includes("application/json")) {
    const data = (await response.json()) as { detail?: string; error?: string; message_zh?: string };
    return data.message_zh ?? data.detail ?? data.error ?? "请求失败";
  }

  const text = await response.text();
  return text || "请求失败";
}
