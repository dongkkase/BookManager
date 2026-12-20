//! WOFF 1 stores the same OpenType tables. Reject changes that cannot be
//! reconstructed byte for byte, including fonts with extra gaps or signatures.
use anyhow::{Result,ensure};
use flate2::{Compression,write::ZlibEncoder};
use std::io::Write;

fn word(data:&[u8],pos:usize)->usize {u16::from_be_bytes(data[pos..pos+2].try_into().unwrap()) as usize}
fn long(data:&[u8],pos:usize)->u32 {u32::from_be_bytes(data[pos..pos+4].try_into().unwrap())}

fn sum(bytes:&[u8],head:bool)->u32 {
    bytes.as_chunks::<4>().0.iter().enumerate().fold(0u32,|acc,(i,v)|{
        if head && i==2 {acc} else {acc.wrapping_add(u32::from_be_bytes(*v))}
    })
}

struct Table {
    index:usize,
    offset:usize,
    size:usize,
}

fn parse(data:&[u8])->Result<Vec<Table>> {
    const INVALID:&str="글꼴 구조 또는 체크섬을 확인하세요.";
    ensure!(data.len()>=12 && data.len()<=32<<20 && data.len().is_multiple_of(4),INVALID);
    ensure!(matches!(long(data,0),0x00010000|0x4f54544f),"TTF와 OTF만 압축합니다.");
    let n=word(data,4);
    let mut at=12+16*n;
    ensure!((1..=4095).contains(&n) && at<=data.len(),INVALID);
    let power=n.ilog2() as usize;
    let search=16<<power;
    ensure!(word(data,6)==search && word(data,8)==power && word(data,10)==n*16-search,INVALID);
    let mut last=0;
    let mut tables=Vec::with_capacity(n);
    let mut head=false;
    for (index,row) in data[12..at].as_chunks::<16>().0.iter().enumerate() {
        let tag=long(row,0);
        let offset=long(row,8) as usize;
        let size=long(row,12) as usize;
        ensure!(tag>last && row[..4].iter().all(|b|(32..=126).contains(b)) &&
            size>0 && offset>=at && offset.is_multiple_of(4) && offset+size.next_multiple_of(4)<=data.len(),INVALID);
        let bytes=&data[offset..offset+size];
        match &row[..4] {
            b"DSIG"=>anyhow::bail!("서명된 글꼴은 원본을 유지합니다."),
            b"head"=>{ensure!(size>=54 && long(bytes,12)==0x5f0f3cf5,INVALID);head=true;}
            b"OS/2"=>ensure!(size>=10 && word(bytes,8)&0x0202==0,"포함 제한이 있는 글꼴입니다."),
            _=>{}
        }
        tables.push(Table{index,offset,size});
        last=tag;
    }
    tables.sort_unstable_by_key(|v|v.offset);
    for v in &tables {
        ensure!(v.offset==at,INVALID);
        let record=12+16*v.index;
        let bytes=&data[at..at+v.size.next_multiple_of(4)];
        ensure!(bytes[v.size..].iter().all(|v|*v==0) &&
            sum(bytes,&data[record..record+4]==b"head")==long(data,record+4),INVALID);
        at+=v.size.next_multiple_of(4);
    }
    ensure!(head && at==data.len() && sum(data,false)==0xb1b0afba,INVALID);
    Ok(tables)
}

pub(super) fn inspect(data:&[u8])->Result<()> {parse(data).map(|_|())}

pub(super) fn compress(data:&[u8],stop:&impl Fn()->bool)->Result<Option<Vec<u8>>> {
    let tables=parse(data)?;
    let mut output=vec![0;44+20*tables.len()];
    output[..4].copy_from_slice(b"wOFF");
    output[4..8].copy_from_slice(&data[..4]);
    output[12..14].copy_from_slice(&data[4..6]);
    output[16..20].copy_from_slice(&(data.len() as u32).to_be_bytes());
    output[21]=1;
    for table in tables {
        ensure!(!stop(),"작업을 중단했습니다.");
        let input=&data[table.offset..table.offset+table.size];
        let mut encoder=ZlibEncoder::new(Vec::new(),Compression::best());
        encoder.write_all(input)?;
        let compressed=encoder.finish()?;
        let coded=if compressed.len()<input.len() {compressed.as_slice()} else {input};
        let old=12+table.index*16;
        let next=44+table.index*20;
        let pos=output.len() as u32;
        output[next..next+4].copy_from_slice(&data[old..old+4]);
        output[next+4..next+8].copy_from_slice(&pos.to_be_bytes());
        output[next+8..next+12].copy_from_slice(&(coded.len() as u32).to_be_bytes());
        output[next+12..next+16].copy_from_slice(&(table.size as u32).to_be_bytes());
        output[next+16..next+20].copy_from_slice(&data[old+4..old+8]);
        output.extend_from_slice(coded);
        output.resize(output.len().next_multiple_of(4),0);
    }
    if output.len()>=data.len() {return Ok(None);}
    let size=output.len() as u32;
    output[8..12].copy_from_slice(&size.to_be_bytes());
    ensure!(leaf::epub::unpack_font(&output,data.len()).as_deref()==Some(data),"변환한 글꼴이 원본과 다릅니다.");
    Ok(Some(output))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn woff_round_trip_keeps_the_physical_order_and_rejects_changed_tables()->Result<()> {
        let mut data=std::fs::read("assets/Reader500.ttf")?;
        let result=compress(&data,&||false)?.unwrap();
        assert!(result.len()<data.len());
        assert!(compress(&data,&||true).is_err());
        assert_eq!(leaf::epub::unpack_font(&result,data.len()).unwrap(),data);
        assert!(inspect(&result).is_err());
        let end=data.len()-1;
        data[end]^=1;
        assert!(inspect(&data).is_err());
        Ok(())
    }
}
