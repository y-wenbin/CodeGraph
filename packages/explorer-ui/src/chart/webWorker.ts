import { settleWebCore, type WebInput } from "./web";

interface WorkerRequest {
  jobId: number;
  input: WebInput;
}

self.onmessage = (event: MessageEvent<WorkerRequest>) => {
  const { jobId, input } = event.data;
  const gen = settleWebCore(input);
  let step = gen.next();
  while (!step.done) step = gen.next();
  const { x, y, r } = step.value;
  self.postMessage(
    { jobId, x, y, r },
    [x.buffer, y.buffer, r.buffer] as unknown as WindowPostMessageOptions
  );
};
