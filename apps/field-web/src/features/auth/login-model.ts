import { fieldRequest } from "../../lib/request.ts";
import type { ApiRequestOptions } from "../../lib/request.ts";

export type LoginCredentials = {
  account: string;
  password: string;
};

export type LoginResult = {
  ok: boolean;
  message: string;
};

export type LoginApi = {
  login(credentials: LoginCredentials): Promise<LoginResult>;
};

export type LoginResponse = {
  ok: boolean;
  researcher_id: string;
};

export type FieldRequest = <T>(path: string, options: ApiRequestOptions) => Promise<T>;

export function createResearcherLoginApi(request: FieldRequest = fieldRequest): LoginApi {
  return {
    async login(credentials) {
      if (!credentials.account.trim() || !credentials.password.trim()) {
        return { ok: false, message: "请输入研究员账号和密码" };
      }

      try {
        const response = await request<LoginResponse>("/api/v1/auth/login", {
          method: "POST",
          body: JSON.stringify({
            researcher_id: credentials.account,
            password: credentials.password,
          }),
        });

        return {
          ok: response.ok,
          message: response.ok ? `研究员 ${response.researcher_id} 已登录` : "登录失败",
        };
      } catch (error) {
        return {
          ok: false,
          message: error instanceof Error ? error.message : "登录失败",
        };
      }
    },
  };
}
