use super::*;
use std::{io::{self,BufRead,Read,Write},process::{Command,Stdio},time::{Duration,Instant}};
use ropey::Rope;

fn header<T:serde::de::DeserializeOwned>(reader:&mut impl BufRead,limit:u64)->Result<T> {
    let mut bytes=Vec::new();
    reader.take(limit).read_until(b'\n',&mut bytes)?;
    ensure!(bytes.last()==Some(&b'\n'),"검색 작업의 응답을 확인하세요.");
    Ok(serde_json::from_slice(&bytes)?)
}

fn input()->Result<Reply> {
    let mut reader=io::stdin().lock();
    let query:Query=header(&mut reader,8<<20)?;
    let mut text=String::new();
    reader.take((MAX_OUTPUT+1) as u64).read_to_string(&mut text)?;
    ensure!(text.len()<=MAX_OUTPUT,"검색할 문서가 너무 큽니다.");
    query.process(text)
}

pub(crate) fn serve()->Result<()> {
    let result=input().map_err(|e|e.to_string());
    let mut out=io::BufWriter::new(io::stdout().lock());
    serde_json::to_writer(&mut out,&result)?;
    out.write_all(b"\n")?;
    if let Ok(reply)=result {out.write_all(reply.insert.as_bytes())?;}
    out.flush()?;
    Ok(())
}

fn exchange(source:&Rope,query:&Query,input:impl Write,output:impl Read)->Result<Reply> {
    let mut writer=io::BufWriter::new(input);
    serde_json::to_writer(&mut writer,query)?;
    writer.write_all(b"\n")?;
    source.write_to(&mut writer)?;
    writer.flush()?;
    drop(writer);
    let mut reader=io::BufReader::new(output);
    let response:Result<Reply,String>=header(&mut reader,8<<20)?;
    let mut reply=response.map_err(anyhow::Error::msg)?;
    reader.take((MAX_OUTPUT+1) as u64).read_to_string(&mut reply.insert)?;
    ensure!(reply.insert.len()<=MAX_OUTPUT && reply.matches.len()<=MAX_RESULTS,"바꾸기 결과가 너무 큽니다.");
    Ok(reply)
}

pub(crate) fn execute(source:&Rope,query:&Query,cancel:&AtomicBool)->Result<Reply> {
    isolated("--text-search-worker",cancel,|input,output|exchange(source,query,input,output))
}

pub(crate) fn isolated<T:Send>(arg:&'static str,cancel:&AtomicBool,
    exchange:impl FnOnce(std::process::ChildStdin,std::process::ChildStdout)->Result<T>+Send)->Result<T> {
    ensure!(!cancel.load(Ordering::Acquire),"검색 취소");
    let mut command=Command::new(std::env::current_exe()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child=command.arg(arg).stdin(Stdio::piped()).stdout(Stdio::piped())
        .stderr(Stdio::null()).spawn().context("검색 작업을 시작하지 못했습니다.")?;
    let input=child.stdin.take().unwrap();
    let output=child.stdout.take().unwrap();
    let start=Instant::now();
    std::thread::scope(|scope|{
        let pipe=scope.spawn(move||exchange(input,output));
        loop {
            let state=child.try_wait();
            if let Ok(Some(status))=state {
                ensure!(status.success(),"정규식 처리 중 오류가 발생했습니다.");
                return pipe.join().map_err(|_|anyhow::anyhow!("검색 작업을 완료할 수 없습니다."))?;
            }
            let stopped=cancel.load(Ordering::Acquire);
            if stopped || start.elapsed()>=Duration::from_secs(5) || state.is_err() {
                let _=child.kill();
                let _=child.wait();
                let _=pipe.join();
                state?;
                ensure!(!stopped,"검색 취소");
                anyhow::bail!("검색 시간이 5초를 넘었습니다. 검색어 또는 정규식을 줄여 주세요.");
            }
            std::thread::sleep(Duration::from_millis(9));
        }
    })
}
