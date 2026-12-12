import { describe, expect, it } from "vitest";
import { understand } from "./understand";
const now = new Date(2026, 11, 11, 12);
describe("literal spans do not suppress external filters", () => {
  it.each([
    ['photos of "東京タワー"', 'image', '"東京タワー"', null, null],
    ['photos of "東京タワー" in 2024', 'image', '"東京タワー"', '2024年1月', '2024年12月'],
    ['2024年 東京の写真.jpg', 'image', '東京の写真.jpg', '2024年1月', '2024年12月'],
    ['photos of "先月の写真" in 2024', 'image', '"先月の写真"', '2024年1月', '2024年12月'],
    ['photos of C:\\test\\先月の写真.jpg in 2024', 'image', 'C:\\test\\先月の写真.jpg', '2024年1月', '2024年12月'],
    ['上個月 "東京タワー" 相片', 'image', '"東京タワー"', '2026年11月', '2026年11月'],
    ['「2024年 相片」', null, '「2024年 相片」', null, null],
    ['"C:\\資料\\2024年 相片.jpg"', null, '"C:\\資料\\2024年 相片.jpg"', null, null],
    ['相片2024年.jpg', 'image', '相片2024年.jpg', null, null],
    ['2024年 台北相片.jpg', 'image', '台北相片.jpg', '2024年1月', '2024年12月'],
    ['photos of "影片 2024" in 2025', 'image', '"影片 2024"', '2025年1月', '2025年12月'],
    ['photos of "report.pdf"', 'image', '"report.pdf"', null, null],
    ['"資料 {0} $& 海岸"', null, '"資料 {0} $& 海岸"', null, null],
  ])("%s", (q, type, text, from, to) => {
    const u=understand(q!,now);
    expect([u.fileType,u.text,u.from?.label??null,u.to?.label??null]).toEqual([type,text,from,to]);
  });
  it("keeps dismissing parsed words and choosing content dates working", () => {
    expect(understand('photos of "東京タワー" in 2024',now,['photos']).fileType).toBeNull();
    expect(understand('photos of "東京タワー" in 2024',now,['in 2024']).from).toBeNull();
    expect(understand('上個月的相片',now,['上個月']).from).toBeNull();
    expect(understand('2024年第三季營業額',now,[],['2024年第三季']).from?.label).toBe('2024年7月');
  });
});
describe("traditional regional file nouns and dates", () => {
  it.each([
    ['上個月的海邊相片','image','海邊','2026年11月','2026年11月'],
    ['上個月的海邊照片','image','海邊','2026年11月','2026年11月'],
    ['上個月的影片','video','','2026年11月','2026年11月'],
    ['上個月的視頻','video','','2026年11月','2026年11月'],
    ['上個月的錄音','audio','','2026年11月','2026年11月'],
    ['上個月的音訊','audio','','2026年11月','2026年11月'],
    ['最近兩個月的會議錄音','audio','會議錄音','2026年10月','2026年12月'],
    ['本週的相片','image','','2026年12月','2026年12月'],
    ['上週的照片','image','','2026年11月','2026年12月'],
    ['上個禮拜的影片','video','','2026年11月','2026年12月'],
    ['2024年3月15號拍攝的相片','image','','2024年3月','2024年3月'],
    ['2024年第三季的照片','image','','2024年7月','2024年9月'],
    ['2024年3月至2024年5月的照片','image','','2024年3月','2024年5月'],
    ['2024年以後的錄音','audio','','2025年1月',null],
    ['用 Python 寫的程式碼','code','',null,null],
    ['影片剪輯軟體',null,'影片剪輯軟體',null,null],
    ['音訊介面',null,'音訊介面',null,null],
    ['麥克風的音訊輸入',null,'麥克風的音訊輸入',null,null],
    ['音訊輸出裝置',null,'音訊輸出裝置',null,null],
    ['照片 coffee 咖啡','image','coffee 咖啡',null,null],
    ['上个月的繁體照片','image','繁體','2026年11月','2026年11月'],
  ])("%s",(q,type,text,from,to)=>{
    const u=understand(q!,now);
    expect([u.fileType,u.text,u.from?.label??null,u.to?.label??null]).toEqual([type,text,from,to]);
  });
  it.each(['2024年第三季營業額','2024年營業額'])("keeps content time in %s",q=>{
    const u=understand(q,now);expect(u.from).toBeNull();expect(u.text).toBe(q);expect(u.aboutDates).not.toBeNull();
  });
});
