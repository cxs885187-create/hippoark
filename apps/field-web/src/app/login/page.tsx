import { product } from "@/lib/product";
import { LoginForm } from "@/features/auth/login-form";

export default function LoginPage() {
  return (
    <main className="grid min-h-[100dvh] place-items-center bg-[var(--surface)] px-5">
      <section className="w-full max-w-md rounded-3xl border border-[var(--line)] bg-white p-7 shadow-sm">
        <p className="font-data text-xs tracking-[0.18em] text-[var(--accent)]">{product.registrationVersion}</p>
        <h1 className="mt-4 text-4xl font-black tracking-[-0.04em]">研究员登录</h1>
        <p className="mt-4 leading-7 text-[var(--muted)]">这里是本地 Field Station 的认证入口。登录成功后只进入研究员工作台，不把真实姓名作为默认标识。</p>
        <LoginForm />
      </section>
    </main>
  );
}
