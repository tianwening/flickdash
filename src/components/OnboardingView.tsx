import { useState } from "react";
import flickdashMark from "../assets/flickdash-mark.svg";
import { useI18n } from "../i18n/i18n";
import type { ToastStyle } from "../launcher/toasts";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { Migration } from "./Migration";
import { markOnboardingCompleted } from "./settings/importHistory";

interface OnboardingViewProps {
  onDone: () => void;
  onImported: () => void;
  notify: (message: string, style?: ToastStyle) => void;
}

export function OnboardingView({ onDone, onImported, notify }: OnboardingViewProps) {
  const { t } = useI18n();
  const [step, setStep] = useState<"welcome" | "pick">("welcome");

  const finish = () => {
    markOnboardingCompleted();
    onDone();
  };

  return (
    <div className="flex h-full w-full items-center justify-center bg-background/95 p-6 backdrop-blur-md">
      <Card className="max-h-full w-full max-w-md space-y-5 overflow-y-auto p-6 shadow-lg">
        {step === "welcome" ? (
          <>
            <div className="space-y-2 text-center">
              <img
                src={flickdashMark}
                alt=""
                aria-hidden="true"
                className="mx-auto mb-3 size-14 select-none rounded-[14px] [box-shadow:0_6px_18px_rgba(var(--c-shadow),0.14)]"
              />
              <h1 className="text-[20px] font-semibold tracking-tight text-foreground">
                {t("onboarding.welcome.title")}
              </h1>
              <p className="text-[13px] text-muted-foreground">
                {t("onboarding.welcome.subtitle")}
              </p>
            </div>
            <div className="flex flex-col gap-2.5">
              <Button type="button" variant="default" size="default" onClick={() => setStep("pick")}>
                {t("onboarding.action.importFromRaycast")}
              </Button>
              <Button type="button" variant="secondary" size="default" onClick={finish}>
                {t("onboarding.action.skipToStart")}
              </Button>
            </div>
            <p className="text-center text-[11px] text-faint-foreground">
              {t("onboarding.welcome.hint")}
            </p>
          </>
        ) : null}

        {step === "pick" ? (
          <>
            <div className="space-y-2 text-center">
              <h1 className="text-[18px] font-semibold tracking-tight text-foreground">
                {t("onboarding.pick.title")}
              </h1>
              <p className="text-[13px] text-muted-foreground">
                {t("onboarding.pick.subtitle")}
              </p>
            </div>
            <Migration onBack={() => setStep("welcome")} onDone={finish} onImported={onImported} notify={notify} />
          </>
        ) : null}
      </Card>
    </div>
  );
}
