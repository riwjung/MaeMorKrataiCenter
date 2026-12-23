import {readingBase, type Saved} from './reading-api';

export const pilotApi = 'http://127.0.0.1:3157';
export function pilotEnabled(){
  return process.env.NEXT_PUBLIC_READING_API === pilotApi && window.location.origin === 'http://127.0.0.1:3156';
}
/** SPEC-006: the local fixture, or a build with NEXT_PUBLIC_SUMMARY=1 (the Worker flag decides the rest). */
export function summaryEnabled(){
  return pilotEnabled() || process.env.NEXT_PUBLIC_SUMMARY === '1';
}
export type PendingSummary = {question_text:string; summary_proof:string};
export type Summary = {answer_th:string; reasoning_th:string; next_step_th:string; evidence_positions:string[]};

export async function summarize(r:Saved,bearer:string,pending:PendingSummary,signal:AbortSignal):Promise<Summary|null>{
  const api = pilotEnabled() ? pilotApi : readingBase();
  if (!summaryEnabled() || !api || r.baseline.result.status !== 'answered' || r.expansion?.result.status !== 'answered') return null;
  const response = await fetch(api.replace(/\/+$/, '')+'/v1/readings/'+encodeURIComponent(r.id)+'/summary',{
    method:'POST',credentials:'omit',cache:'no-store',referrerPolicy:'strict-origin',redirect:'error',signal,
    headers:{'Content-Type':'application/json',Authorization:'Bearer '+bearer},
    body:JSON.stringify({...pending,consent:true}),
  });
  if (response.status!==200) return null;
  const result:Summary = await response.json();
  const lines=[result.answer_th,result.reasoning_th,result.next_step_th];
  if (lines.some(line=>typeof line!=='string'||!line.trim()||/[<>]/.test(line)) || Array.from(lines.join('')).length>1300) return null;
  const evidence=result.evidence_positions;
  if(!Array.isArray(evidence)||evidence.length!==2||evidence[1]!=='expansion'||
    !r.baseline.cards.some(c=>c.position===evidence[0])||
    (r.expansion.advice_target&&r.expansion.advice_target!==evidence[0]))return null;
  return result;
}
