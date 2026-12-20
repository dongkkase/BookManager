use super::*;
use std::io::{self,BufReader,BufWriter,BufRead,Read,Write};

fn read_line<T:serde::de::DeserializeOwned>(reader:&mut impl BufRead,limit:usize)->Result<Option<T>> {
    let mut line=vec![];
    reader.take((limit+1) as u64).read_until(b'\n',&mut line)?;
    if line.is_empty() {return Ok(None);}
    ensure!(line.last()==Some(&b'\n') && line.len()<=limit,"장별 검색 데이터가 허용량을 넘습니다.");
    Ok(Some(serde_json::from_slice(&line)?))
}

pub(crate) fn serve()->Result<()> {
    let mut reader=io::stdin().lock();
    let mut writer=BufWriter::new(io::stdout().lock());
    let query:Query=read_line(&mut reader,1<<20)?.context("검색 옵션을 확인하세요.")?;
    let re=query.expression();
    for _ in 0..CHAPTERS {
        let Some(request)=read_line(&mut reader,DOCUMENT)? else {break;};
        let result=match &re {
            Ok(expr)=>engine(request,expr,&query).map_err(|e|e.to_string()),
            Err(e)=>Err(e.to_string()),
        };
        serde_json::to_writer(&mut writer,&result)?;
        writer.write_all(b"\n")?;
        writer.flush()?;
    }
    Ok(())
}

pub(super) fn batch(query:&Query,lines:Vec<(usize,Request)>,cancel:&AtomicBool,mut receive:impl FnMut(usize,Answer)->Result<()>+Send)
    ->Result<()> {
    if lines.is_empty() {return Ok(());}
    if !query.regex {
        let text=query.expression()?;
        for (i,request) in lines {
            check(&||cancel.load(Ordering::Acquire))?;
            receive(i,engine(request,&text,query)?)?;
        }
        return Ok(());
    }
    crate::cleaner::search::isolated("--writer-search-worker",cancel,move|input,output|{
        let mut input=BufWriter::new(input);
        let mut output=BufReader::new(output);
        serde_json::to_writer(&mut input,query)?;
        input.write_all(b"\n")?;
        for (i,request) in lines {
            serde_json::to_writer(&mut input,&request)?;
            input.write_all(b"\n")?;
            input.flush()?;
            let result:Result<Answer,String>=read_line(&mut output,DOCUMENT)?.context("정규식 검색을 완료하지 못했습니다.")?;
            let answer=result.map_err(anyhow::Error::msg)?;
            receive(i,answer)?;
        }
        Ok(())
    })
}
