import { fieldRequest } from "../../lib/request.ts";
import type { ApiRequestOptions } from "../../lib/request.ts";

export type ResearcherSessionRequest = (path: string, options: ApiRequestOptions) => Promise<unknown>;

const defaultResearcherSessionRequest: ResearcherSessionRequest = (path, options) => fieldRequest(path, options);

export function createResearcherSessionProbe(request: ResearcherSessionRequest = defaultResearcherSessionRequest) {
  return async function probeResearcherSession(): Promise<boolean> {
    try {
      await request("/api/v1/subjects", { method: "GET" });
      return true;
    } catch {
      return false;
    }
  };
}

export const probeResearcherSession = createResearcherSessionProbe();
