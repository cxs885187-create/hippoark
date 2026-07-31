import { product } from "@/lib/product";

export default function LoginPage() {
  return (
    <main className="grid min-h-[100dvh] place-items-center bg-[var(--surface)] px-5">
      <section className="w-full max-w-md rounded-3xl border border-[var(--line)] bg-white p-7 shadow-sm">
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">{product.registrationVersion}</p>
        <h1 className="mt-4 text-4xl font-black tracking-[-0.04em]">研究员登录</h1>
        <p className="mt-4 leading-7 text-[var(--muted)]">这里是本地 Field Station 的认证入口，后续任务会接入安全 Cookie 登录。</p>
        <form className="mt-7 grid gap-4">
          <label className="grid gap-2 text-sm font-semibold">
            研究员账号
            <input className="rounded-2xl border border-[var(--line)] px-4 py-3 font-normal" placeholder="请输入账号" />
          </label>
          <label className="grid gap-2 text-sm font-semibold">
            密码
            <input className="rounded-2xl border border-[var(--line)] px-4 py-3 font-normal" placeholder="请输入密码" type="password" />
          </label>
          <button className="rounded-full bg-[var(--accent)] px-5 py-3 font-semibold text-white" type="button">
            进入工作站
          </button>
        </form>
      </section>
    </main>
  );
}
