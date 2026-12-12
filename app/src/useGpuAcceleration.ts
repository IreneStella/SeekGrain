import { useEffect, useState } from "react";
import { api, type GpuCheck } from "./api";
import { useSwitchSetting } from "./useSwitchSetting";

const read = (settings: { gpuAcceleration: boolean }) => settings.gpuAcceleration;
const write = (enabled: boolean) => api.setGpuAcceleration(enabled);

export function useGpuAcceleration() {
  const setting = useSwitchSetting(read, write);
  const [found, setFound] = useState<{ gpu: string | null; sharedGpu: string | null; check: GpuCheck | null } | undefined>(undefined);

  useEffect(() => {
    let cancelled = false;
    api
      .embeddingGpu()
      .then(
        (found) =>
          !cancelled &&
          setFound({
            gpu: found && !found.shared ? found.name : null,
            sharedGpu: found?.shared ? found.name : null,
            check: found?.check ?? null,
          }),
      )
      .catch(() => !cancelled && setFound({ gpu: null, sharedGpu: null, check: null }));
    return () => {
      cancelled = true;
    };
  }, []);

  return { ...setting, gpu: found?.gpu, sharedGpu: found?.sharedGpu ?? null, check: found?.check ?? null };
}
