import { SiteHeader } from '@/components/site-header';
import { PreflopTree } from '@/components/preflop-tree';

export const metadata = {
  title: '프리플랍 트리 탐색',
  description:
    '9맥스 프리플랍을 포지션별 액션으로 따라가며 보는 레인지. 폴드, 림프, 레이즈, 올인을 직접 골라 다음 사람의 전략을 확인하세요.',
};

export default function PreflopTreePage() {
  return (
    <>
      <SiteHeader />
      <main className="safe-pad-x mx-auto flex min-h-[calc(100dvh-3.5rem)] max-w-5xl flex-col pb-[calc(env(safe-area-inset-bottom)+16px)] pt-3">
        <header className="mb-3">
          <h1 className="font-display text-[20px] font-bold tracking-[-0.015em]">
            프리플랍 트리 탐색
          </h1>
          <p className="text-fg-muted mt-1 text-[12px] leading-[1.55]">
            앞사람 액션을 차례로 고르면 다음 사람의 레인지가 나와요. 자체 솔버로 푼 근사치라 깊은
            스택일수록 실제 균형과 차이가 커집니다.
          </p>
        </header>
        <PreflopTree />
      </main>
    </>
  );
}
