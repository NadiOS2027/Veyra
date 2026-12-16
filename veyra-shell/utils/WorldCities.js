.pragma library

// Global major city dataset for Veyra Weather manual location selection (~68 countries/regions, 230+ cities).
// Used alongside live Open-Meteo global geocoding for any town/city worldwide.
var CITIES = [
    // China (all provinces/municipalities/major hubs)
    { name: "Beijing", zh: "北京", cc: "CN", country: "China", countryZh: "中国", lat: 39.9042, lon: 116.4074 },
    { name: "Shanghai", zh: "上海", cc: "CN", country: "China", countryZh: "中国", lat: 31.2304, lon: 121.4737 },
    { name: "Guangzhou", zh: "广州", cc: "CN", country: "China", countryZh: "中国", lat: 23.1291, lon: 113.2644 },
    { name: "Shenzhen", zh: "深圳", cc: "CN", country: "China", countryZh: "中国", lat: 22.5431, lon: 114.0579 },
    { name: "Hangzhou", zh: "杭州", cc: "CN", country: "China", countryZh: "中国", lat: 30.2741, lon: 120.1551 },
    { name: "Chengdu", zh: "成都", cc: "CN", country: "China", countryZh: "中国", lat: 30.5728, lon: 104.0668 },
    { name: "Chongqing", zh: "重庆", cc: "CN", country: "China", countryZh: "中国", lat: 29.5630, lon: 106.5516 },
    { name: "Wuhan", zh: "武汉", cc: "CN", country: "China", countryZh: "中国", lat: 30.5928, lon: 114.3055 },
    { name: "Xi'an", zh: "西安", cc: "CN", country: "China", countryZh: "中国", lat: 34.3416, lon: 108.9398 },
    { name: "Nanjing", zh: "南京", cc: "CN", country: "China", countryZh: "中国", lat: 32.0603, lon: 118.7969 },
    { name: "Suzhou", zh: "苏州", cc: "CN", country: "China", countryZh: "中国", lat: 31.2989, lon: 120.5853 },
    { name: "Tianjin", zh: "天津", cc: "CN", country: "China", countryZh: "中国", lat: 39.3434, lon: 117.3616 },
    { name: "Changsha", zh: "长沙", cc: "CN", country: "China", countryZh: "中国", lat: 28.2282, lon: 112.9388 },
    { name: "Qingdao", zh: "青岛", cc: "CN", country: "China", countryZh: "中国", lat: 36.0671, lon: 120.3826 },
    { name: "Dalian", zh: "大连", cc: "CN", country: "China", countryZh: "中国", lat: 38.9140, lon: 121.6147 },
    { name: "Xiamen", zh: "厦门", cc: "CN", country: "China", countryZh: "中国", lat: 24.4798, lon: 118.0894 },
    { name: "Kunming", zh: "昆明", cc: "CN", country: "China", countryZh: "中国", lat: 24.8801, lon: 102.8329 },
    { name: "Harbin", zh: "哈尔滨", cc: "CN", country: "China", countryZh: "中国", lat: 45.8038, lon: 126.5350 },
    { name: "Shenyang", zh: "沈阳", cc: "CN", country: "China", countryZh: "中国", lat: 41.8057, lon: 123.4315 },
    { name: "Changchun", zh: "长春", cc: "CN", country: "China", countryZh: "中国", lat: 43.8171, lon: 125.3235 },
    { name: "Zhengzhou", zh: "郑州", cc: "CN", country: "China", countryZh: "中国", lat: 34.7466, lon: 113.6253 },
    { name: "Jinan", zh: "济南", cc: "CN", country: "China", countryZh: "中国", lat: 36.6512, lon: 117.1201 },
    { name: "Hefei", zh: "合肥", cc: "CN", country: "China", countryZh: "中国", lat: 31.8206, lon: 117.2272 },
    { name: "Fuzhou", zh: "福州", cc: "CN", country: "China", countryZh: "中国", lat: 26.0745, lon: 119.2965 },
    { name: "Nanchang", zh: "南昌", cc: "CN", country: "China", countryZh: "中国", lat: 28.6829, lon: 115.8582 },
    { name: "Nanning", zh: "南宁", cc: "CN", country: "China", countryZh: "中国", lat: 22.8170, lon: 108.3665 },
    { name: "Haikou", zh: "海口", cc: "CN", country: "China", countryZh: "中国", lat: 20.0444, lon: 110.1999 },
    { name: "Sanya", zh: "三亚", cc: "CN", country: "China", countryZh: "中国", lat: 18.2528, lon: 109.5119 },
    { name: "Guiyang", zh: "贵阳", cc: "CN", country: "China", countryZh: "中国", lat: 26.6470, lon: 106.6302 },
    { name: "Lanzhou", zh: "兰州", cc: "CN", country: "China", countryZh: "中国", lat: 36.0611, lon: 103.8343 },
    { name: "Taiyuan", zh: "太原", cc: "CN", country: "China", countryZh: "中国", lat: 37.8706, lon: 112.5489 },
    { name: "Shijiazhuang", zh: "石家庄", cc: "CN", country: "China", countryZh: "中国", lat: 38.0428, lon: 114.5149 },
    { name: "Hohhot", zh: "呼和浩特", cc: "CN", country: "China", countryZh: "中国", lat: 40.8424, lon: 111.7492 },
    { name: "Yinchuan", zh: "银川", cc: "CN", country: "China", countryZh: "中国", lat: 38.4872, lon: 106.2309 },
    { name: "Xining", zh: "西宁", cc: "CN", country: "China", countryZh: "中国", lat: 36.6171, lon: 101.7782 },
    { name: "Urumqi", zh: "乌鲁木齐", cc: "CN", country: "China", countryZh: "中国", lat: 43.8256, lon: 87.6168 },
    { name: "Lhasa", zh: "拉萨", cc: "CN", country: "China", countryZh: "中国", lat: 29.6500, lon: 91.1000 },
    { name: "Ningbo", zh: "宁波", cc: "CN", country: "China", countryZh: "中国", lat: 29.8683, lon: 121.5440 },
    { name: "Wuxi", zh: "无锡", cc: "CN", country: "China", countryZh: "中国", lat: 31.4912, lon: 120.3119 },
    { name: "Zhuhai", zh: "珠海", cc: "CN", country: "China", countryZh: "中国", lat: 22.2710, lon: 113.5767 },
    { name: "Dongguan", zh: "东莞", cc: "CN", country: "China", countryZh: "中国", lat: 23.0207, lon: 113.7518 },
    { name: "Foshan", zh: "佛山", cc: "CN", country: "China", countryZh: "中国", lat: 23.0215, lon: 113.1214 },
    { name: "Hong Kong", zh: "香港", cc: "HK", country: "Hong Kong SAR", countryZh: "中国香港", lat: 22.3193, lon: 114.1694 },
    { name: "Macau", zh: "澳门", cc: "MO", country: "Macau SAR", countryZh: "中国澳门", lat: 22.1987, lon: 113.5439 },
    { name: "Taipei", zh: "台北", cc: "TW", country: "Taiwan", countryZh: "中国台湾", lat: 25.0330, lon: 121.5654 },
    { name: "Kaohsiung", zh: "高雄", cc: "TW", country: "Taiwan", countryZh: "中国台湾", lat: 22.6273, lon: 120.3014 },
    { name: "Taichung", zh: "台中", cc: "TW", country: "Taiwan", countryZh: "中国台湾", lat: 24.1477, lon: 120.6736 },

    // Japan & Korea
    { name: "Tokyo", zh: "东京", cc: "JP", country: "Japan", countryZh: "日本", lat: 35.6762, lon: 139.6503 },
    { name: "Osaka", zh: "大阪", cc: "JP", country: "Japan", countryZh: "日本", lat: 34.6937, lon: 135.5023 },
    { name: "Kyoto", zh: "京都", cc: "JP", country: "Japan", countryZh: "日本", lat: 35.0116, lon: 135.7681 },
    { name: "Yokohama", zh: "横滨", cc: "JP", country: "Japan", countryZh: "日本", lat: 35.4437, lon: 139.6380 },
    { name: "Nagoya", zh: "名古屋", cc: "JP", country: "Japan", countryZh: "日本", lat: 35.1815, lon: 136.9066 },
    { name: "Fukuoka", zh: "福冈", cc: "JP", country: "Japan", countryZh: "日本", lat: 33.5902, lon: 130.4017 },
    { name: "Sapporo", zh: "札幌", cc: "JP", country: "Japan", countryZh: "日本", lat: 43.0618, lon: 141.3545 },
    { name: "Naha", zh: "那霸", cc: "JP", country: "Japan", countryZh: "日本", lat: 26.2124, lon: 127.6809 },
    { name: "Seoul", zh: "首尔", cc: "KR", country: "South Korea", countryZh: "韩国", lat: 37.5665, lon: 126.9780 },
    { name: "Busan", zh: "釜山", cc: "KR", country: "South Korea", countryZh: "韩国", lat: 35.1796, lon: 129.0756 },
    { name: "Incheon", zh: "仁川", cc: "KR", country: "South Korea", countryZh: "韩国", lat: 37.4563, lon: 126.7052 },
    { name: "Jeju", zh: "济州", cc: "KR", country: "South Korea", countryZh: "韩国", lat: 33.4996, lon: 126.5312 },
    { name: "Ulaanbaatar", zh: "乌兰巴托", cc: "MN", country: "Mongolia", countryZh: "蒙古", lat: 47.8864, lon: 106.9057 },

    // Southeast & South Asia
    { name: "Singapore", zh: "新加坡", cc: "SG", country: "Singapore", countryZh: "新加坡", lat: 1.3521, lon: 103.8198 },
    { name: "Kuala Lumpur", zh: "吉隆坡", cc: "MY", country: "Malaysia", countryZh: "马来西亚", lat: 3.1390, lon: 101.6869 },
    { name: "Penang", zh: "槟城", cc: "MY", country: "Malaysia", countryZh: "马来西亚", lat: 5.4141, lon: 100.3288 },
    { name: "Johor Bahru", zh: "新山", cc: "MY", country: "Malaysia", countryZh: "马来西亚", lat: 1.4927, lon: 103.7414 },
    { name: "Bangkok", zh: "曼谷", cc: "TH", country: "Thailand", countryZh: "泰国", lat: 13.7563, lon: 100.5018 },
    { name: "Chiang Mai", zh: "清迈", cc: "TH", country: "Thailand", countryZh: "泰国", lat: 18.7883, lon: 98.9853 },
    { name: "Phuket", zh: "普吉岛", cc: "TH", country: "Thailand", countryZh: "泰国", lat: 7.8804, lon: 98.3923 },
    { name: "Jakarta", zh: "雅加达", cc: "ID", country: "Indonesia", countryZh: "印度尼西亚", lat: -6.2088, lon: 106.8456 },
    { name: "Denpasar (Bali)", zh: "巴厘岛", cc: "ID", country: "Indonesia", countryZh: "印度尼西亚", lat: -8.6705, lon: 115.2126 },
    { name: "Surabaya", zh: "泗水", cc: "ID", country: "Indonesia", countryZh: "印度尼西亚", lat: -7.2575, lon: 112.7521 },
    { name: "Manila", zh: "马尼拉", cc: "PH", country: "Philippines", countryZh: "菲律宾", lat: 14.5995, lon: 120.9842 },
    { name: "Cebu", zh: "宿务", cc: "PH", country: "Philippines", countryZh: "菲律宾", lat: 10.3157, lon: 123.8854 },
    { name: "Hanoi", zh: "河内", cc: "VN", country: "Vietnam", countryZh: "越南", lat: 21.0278, lon: 105.8342 },
    { name: "Ho Chi Minh City", zh: "胡志明市", cc: "VN", country: "Vietnam", countryZh: "越南", lat: 10.8231, lon: 106.6297 },
    { name: "Da Nang", zh: "岘港", cc: "VN", country: "Vietnam", countryZh: "越南", lat: 16.0544, lon: 108.2022 },
    { name: "Phnom Penh", zh: "金边", cc: "KH", country: "Cambodia", countryZh: "柬埔寨", lat: 11.5564, lon: 104.9282 },
    { name: "Vientiane", zh: "万象", cc: "LA", country: "Laos", countryZh: "老挝", lat: 17.9757, lon: 102.6331 },
    { name: "Yangon", zh: "仰光", cc: "MM", country: "Myanmar", countryZh: "缅甸", lat: 16.8409, lon: 96.1735 },
    { name: "New Delhi", zh: "新德里", cc: "IN", country: "India", countryZh: "印度", lat: 28.6139, lon: 77.2090 },
    { name: "Mumbai", zh: "孟买", cc: "IN", country: "India", countryZh: "印度", lat: 19.0760, lon: 72.8777 },
    { name: "Bengaluru", zh: "班加罗尔", cc: "IN", country: "India", countryZh: "印度", lat: 12.9716, lon: 77.5946 },
    { name: "Chennai", zh: "金奈", cc: "IN", country: "India", countryZh: "印度", lat: 13.0827, lon: 80.2707 },
    { name: "Hyderabad", zh: "海得拉巴", cc: "IN", country: "India", countryZh: "印度", lat: 17.3850, lon: 78.4867 },
    { name: "Karachi", zh: "卡拉奇", cc: "PK", country: "Pakistan", countryZh: "巴基斯坦", lat: 24.8607, lon: 67.0011 },
    { name: "Lahore", zh: "拉合尔", cc: "PK", country: "Pakistan", countryZh: "巴基斯坦", lat: 31.5204, lon: 74.3587 },
    { name: "Dhaka", zh: "达卡", cc: "BD", country: "Bangladesh", countryZh: "孟加拉国", lat: 23.8103, lon: 90.4125 },
    { name: "Colombo", zh: "科伦坡", cc: "LK", country: "Sri Lanka", countryZh: "斯里兰卡", lat: 6.9271, lon: 79.8612 },
    { name: "Kathmandu", zh: "加德满都", cc: "NP", country: "Nepal", countryZh: "尼泊尔", lat: 27.7172, lon: 85.3240 },
    { name: "Almaty", zh: "阿拉木图", cc: "KZ", country: "Kazakhstan", countryZh: "哈萨克斯坦", lat: 43.2220, lon: 76.8512 },
    { name: "Astana", zh: "阿斯塔纳", cc: "KZ", country: "Kazakhstan", countryZh: "哈萨克斯坦", lat: 51.1605, lon: 71.4704 },
    { name: "Tashkent", zh: "塔什干", cc: "UZ", country: "Uzbekistan", countryZh: "乌兹别克斯坦", lat: 41.2995, lon: 69.2401 },

    // Middle East
    { name: "Dubai", zh: "迪拜", cc: "AE", country: "United Arab Emirates", countryZh: "阿联酋", lat: 25.2048, lon: 55.2708 },
    { name: "Abu Dhabi", zh: "阿布扎比", cc: "AE", country: "United Arab Emirates", countryZh: "阿联酋", lat: 24.4539, lon: 54.3773 },
    { name: "Riyadh", zh: "利雅得", cc: "SA", country: "Saudi Arabia", countryZh: "沙特阿拉伯", lat: 24.7136, lon: 46.6753 },
    { name: "Jeddah", zh: "吉达", cc: "SA", country: "Saudi Arabia", countryZh: "沙特阿拉伯", lat: 21.4858, lon: 39.1925 },
    { name: "Doha", zh: "多哈", cc: "QA", country: "Qatar", countryZh: "卡塔尔", lat: 25.2854, lon: 51.5310 },
    { name: "Muscat", zh: "马斯喀特", cc: "OM", country: "Oman", countryZh: "阿曼", lat: 23.5880, lon: 58.3829 },
    { name: "Tel Aviv", zh: "特拉维夫", cc: "IL", country: "Israel", countryZh: "以色列", lat: 32.0853, lon: 34.7818 },
    { name: "Jerusalem", zh: "耶路撒冷", cc: "IL", country: "Israel", countryZh: "以色列", lat: 31.7683, lon: 35.2137 },
    { name: "Amman", zh: "安曼", cc: "JO", country: "Jordan", countryZh: "约旦", lat: 31.9454, lon: 35.9284 },
    { name: "Istanbul", zh: "伊斯坦布尔", cc: "TR", country: "Turkey", countryZh: "土耳其", lat: 41.0082, lon: 28.9784 },
    { name: "Ankara", zh: "安卡拉", cc: "TR", country: "Turkey", countryZh: "土耳其", lat: 39.9334, lon: 32.8597 },

    // Europe
    { name: "London", zh: "伦敦", cc: "GB", country: "United Kingdom", countryZh: "英国", lat: 51.5072, lon: -0.1276 },
    { name: "Manchester", zh: "曼彻斯特", cc: "GB", country: "United Kingdom", countryZh: "英国", lat: 53.4808, lon: -2.2426 },
    { name: "Edinburgh", zh: "爱丁堡", cc: "GB", country: "United Kingdom", countryZh: "英国", lat: 55.9533, lon: -3.1883 },
    { name: "Birmingham", zh: "伯明翰", cc: "GB", country: "United Kingdom", countryZh: "英国", lat: 52.4862, lon: -1.8904 },
    { name: "Paris", zh: "巴黎", cc: "FR", country: "France", countryZh: "法国", lat: 48.8566, lon: 2.3522 },
    { name: "Lyon", zh: "里昂", cc: "FR", country: "France", countryZh: "法国", lat: 45.7640, lon: 4.8357 },
    { name: "Marseille", zh: "马赛", cc: "FR", country: "France", countryZh: "法国", lat: 43.2965, lon: 5.3698 },
    { name: "Nice", zh: "尼斯", cc: "FR", country: "France", countryZh: "法国", lat: 43.7102, lon: 7.2620 },
    { name: "Berlin", zh: "柏林", cc: "DE", country: "Germany", countryZh: "德国", lat: 52.5200, lon: 13.4050 },
    { name: "Munich", zh: "慕尼黑", cc: "DE", country: "Germany", countryZh: "德国", lat: 48.1351, lon: 11.5820 },
    { name: "Frankfurt", zh: "法兰克福", cc: "DE", country: "Germany", countryZh: "德国", lat: 50.1109, lon: 8.6821 },
    { name: "Hamburg", zh: "汉堡", cc: "DE", country: "Germany", countryZh: "德国", lat: 53.5511, lon: 9.9937 },
    { name: "Cologne", zh: "科隆", cc: "DE", country: "Germany", countryZh: "德国", lat: 50.9375, lon: 6.9603 },
    { name: "Madrid", zh: "马德里", cc: "ES", country: "Spain", countryZh: "西班牙", lat: 40.4168, lon: -3.7038 },
    { name: "Barcelona", zh: "巴塞罗那", cc: "ES", country: "Spain", countryZh: "西班牙", lat: 41.3874, lon: 2.1686 },
    { name: "Seville", zh: "塞维利亚", cc: "ES", country: "Spain", countryZh: "西班牙", lat: 37.3891, lon: -5.9845 },
    { name: "Rome", zh: "罗马", cc: "IT", country: "Italy", countryZh: "意大利", lat: 41.9028, lon: 12.4964 },
    { name: "Milan", zh: "米兰", cc: "IT", country: "Italy", countryZh: "意大利", lat: 45.4642, lon: 9.1900 },
    { name: "Venice", zh: "威尼斯", cc: "IT", country: "Italy", countryZh: "意大利", lat: 45.4408, lon: 12.3155 },
    { name: "Florence", zh: "佛罗伦萨", cc: "IT", country: "Italy", countryZh: "意大利", lat: 43.7696, lon: 11.2558 },
    { name: "Amsterdam", zh: "阿姆斯特丹", cc: "NL", country: "Netherlands", countryZh: "荷兰", lat: 52.3676, lon: 4.9041 },
    { name: "Rotterdam", zh: "鹿特丹", cc: "NL", country: "Netherlands", countryZh: "荷兰", lat: 51.9244, lon: 4.4777 },
    { name: "Brussels", zh: "布鲁塞尔", cc: "BE", country: "Belgium", countryZh: "比利时", lat: 50.8503, lon: 4.3517 },
    { name: "Zurich", zh: "苏黎世", cc: "CH", country: "Switzerland", countryZh: "瑞士", lat: 47.3769, lon: 8.5417 },
    { name: "Geneva", zh: "日内瓦", cc: "CH", country: "Switzerland", countryZh: "瑞士", lat: 46.2044, lon: 6.1432 },
    { name: "Bern", zh: "伯尔尼", cc: "CH", country: "Switzerland", countryZh: "瑞士", lat: 46.9480, lon: 7.4474 },
    { name: "Vienna", zh: "维也纳", cc: "AT", country: "Austria", countryZh: "奥地利", lat: 48.2082, lon: 16.3738 },
    { name: "Prague", zh: "布拉格", cc: "CZ", country: "Czechia", countryZh: "捷克", lat: 50.0755, lon: 14.4378 },
    { name: "Warsaw", zh: "华沙", cc: "PL", country: "Poland", countryZh: "波兰", lat: 52.2297, lon: 21.0122 },
    { name: "Krakow", zh: "克拉科夫", cc: "PL", country: "Poland", countryZh: "波兰", lat: 50.0647, lon: 19.9450 },
    { name: "Budapest", zh: "布达佩斯", cc: "HU", country: "Hungary", countryZh: "匈牙利", lat: 47.4979, lon: 19.0402 },
    { name: "Bucharest", zh: "布加勒斯特", cc: "RO", country: "Romania", countryZh: "罗马尼亚", lat: 44.4268, lon: 26.1025 },
    { name: "Stockholm", zh: "斯德哥尔摩", cc: "SE", country: "Sweden", countryZh: "瑞典", lat: 59.3293, lon: 18.0686 },
    { name: "Gothenburg", zh: "哥德堡", cc: "SE", country: "Sweden", countryZh: "瑞典", lat: 57.7089, lon: 11.9746 },
    { name: "Oslo", zh: "奥斯陆", cc: "NO", country: "Norway", countryZh: "挪威", lat: 59.9139, lon: 10.7522 },
    { name: "Bergen", zh: "卑尔根", cc: "NO", country: "Norway", countryZh: "挪威", lat: 60.3913, lon: 5.3221 },
    { name: "Copenhagen", zh: "哥本哈根", cc: "DK", country: "Denmark", countryZh: "丹麦", lat: 55.6761, lon: 12.5683 },
    { name: "Helsinki", zh: "赫尔辛基", cc: "FI", country: "Finland", countryZh: "芬兰", lat: 60.1699, lon: 24.9384 },
    { name: "Reykjavik", zh: "雷克雅未克", cc: "IS", country: "Iceland", countryZh: "冰岛", lat: 64.1466, lon: -21.9426 },
    { name: "Dublin", zh: "都柏林", cc: "IE", country: "Ireland", countryZh: "爱尔兰", lat: 53.3498, lon: -6.2603 },
    { name: "Lisbon", zh: "里斯本", cc: "PT", country: "Portugal", countryZh: "葡萄牙", lat: 38.7223, lon: -9.1393 },
    { name: "Porto", zh: "波尔图", cc: "PT", country: "Portugal", countryZh: "葡萄牙", lat: 41.1579, lon: -8.6291 },
    { name: "Athens", zh: "雅典", cc: "GR", country: "Greece", countryZh: "希腊", lat: 37.9838, lon: 23.7275 },
    { name: "Moscow", zh: "莫斯科", cc: "RU", country: "Russia", countryZh: "俄罗斯", lat: 55.7558, lon: 37.6173 },
    { name: "Saint Petersburg", zh: "圣彼得堡", cc: "RU", country: "Russia", countryZh: "俄罗斯", lat: 59.9311, lon: 30.3609 },
    { name: "Novosibirsk", zh: "新西伯利亚", cc: "RU", country: "Russia", countryZh: "俄罗斯", lat: 55.0084, lon: 82.9357 },
    { name: "Vladivostok", zh: "符拉迪沃斯托克", cc: "RU", country: "Russia", countryZh: "俄罗斯", lat: 43.1155, lon: 131.8855 },
    { name: "Kyiv", zh: "基辅", cc: "UA", country: "Ukraine", countryZh: "乌克兰", lat: 50.4501, lon: 30.5234 },

    // North America
    { name: "New York", zh: "纽约", cc: "US", country: "United States", countryZh: "美国", lat: 40.7128, lon: -74.0060 },
    { name: "San Francisco", zh: "旧金山", cc: "US", country: "United States", countryZh: "美国", lat: 37.7749, lon: -122.4194 },
    { name: "Los Angeles", zh: "洛杉矶", cc: "US", country: "United States", countryZh: "美国", lat: 34.0522, lon: -118.2437 },
    { name: "Seattle", zh: "西雅图", cc: "US", country: "United States", countryZh: "美国", lat: 47.6062, lon: -122.3321 },
    { name: "Chicago", zh: "芝加哥", cc: "US", country: "United States", countryZh: "美国", lat: 41.8781, lon: -87.6298 },
    { name: "Boston", zh: "波士顿", cc: "US", country: "United States", countryZh: "美国", lat: 42.3601, lon: -71.0589 },
    { name: "Austin", zh: "奥斯汀", cc: "US", country: "United States", countryZh: "美国", lat: 30.2672, lon: -97.7431 },
    { name: "Washington", zh: "华盛顿", cc: "US", country: "United States", countryZh: "美国", lat: 38.9072, lon: -77.0369 },
    { name: "Miami", zh: "迈阿密", cc: "US", country: "United States", countryZh: "美国", lat: 25.7617, lon: -80.1918 },
    { name: "Denver", zh: "丹佛", cc: "US", country: "United States", countryZh: "美国", lat: 39.7392, lon: -104.9903 },
    { name: "Honolulu", zh: "火奴鲁鲁", cc: "US", country: "United States", countryZh: "美国", lat: 21.3069, lon: -157.8583 },
    { name: "Toronto", zh: "多伦多", cc: "CA", country: "Canada", countryZh: "加拿大", lat: 43.6532, lon: -79.3832 },
    { name: "Vancouver", zh: "温哥华", cc: "CA", country: "Canada", countryZh: "加拿大", lat: 49.2827, lon: -123.1207 },
    { name: "Montreal", zh: "蒙特利尔", cc: "CA", country: "Canada", countryZh: "加拿大", lat: 45.5017, lon: -73.5673 },
    { name: "Calgary", zh: "卡尔加里", cc: "CA", country: "Canada", countryZh: "加拿大", lat: 51.0447, lon: -114.0719 },
    { name: "Ottawa", zh: "渥太华", cc: "CA", country: "Canada", countryZh: "加拿大", lat: 45.4215, lon: -75.6972 },
    { name: "Mexico City", zh: "墨西哥城", cc: "MX", country: "Mexico", countryZh: "墨西哥", lat: 19.4326, lon: -99.1332 },
    { name: "Guadalajara", zh: "瓜达拉哈拉", cc: "MX", country: "Mexico", countryZh: "墨西哥", lat: 20.6597, lon: -103.3496 },
    { name: "Havana", zh: "哈瓦那", cc: "CU", country: "Cuba", countryZh: "古巴", lat: 23.1136, lon: -82.3666 },
    { name: "Panama City", zh: "巴拿马城", cc: "PA", country: "Panama", countryZh: "巴拿马", lat: 8.9824, lon: -79.5199 },

    // South America
    { name: "Sao Paulo", zh: "圣保罗", cc: "BR", country: "Brazil", countryZh: "巴西", lat: -23.5505, lon: -46.6333 },
    { name: "Rio de Janeiro", zh: "里约热内卢", cc: "BR", country: "Brazil", countryZh: "巴西", lat: -22.9068, lon: -43.1729 },
    { name: "Brasilia", zh: "巴西利亚", cc: "BR", country: "Brazil", countryZh: "巴西", lat: -15.7975, lon: -47.8919 },
    { name: "Buenos Aires", zh: "布宜诺斯艾利斯", cc: "AR", country: "Argentina", countryZh: "阿根廷", lat: -34.6037, lon: -58.3816 },
    { name: "Santiago", zh: "圣地亚哥", cc: "CL", country: "Chile", countryZh: "智利", lat: -33.4489, lon: -70.6693 },
    { name: "Bogota", zh: "波哥大", cc: "CO", country: "Colombia", countryZh: "哥伦比亚", lat: 4.7110, lon: -74.0721 },
    { name: "Medellin", zh: "麦德林", cc: "CO", country: "Colombia", countryZh: "哥伦比亚", lat: 6.2442, lon: -75.5812 },
    { name: "Lima", zh: "利马", cc: "PE", country: "Peru", countryZh: "秘鲁", lat: -12.0464, lon: -77.0428 },
    { name: "Quito", zh: "基多", cc: "EC", country: "Ecuador", countryZh: "厄瓜多尔", lat: -0.1807, lon: -78.4678 },
    { name: "Montevideo", zh: "蒙得维的亚", cc: "UY", country: "Uruguay", countryZh: "乌拉圭", lat: -34.9011, lon: -56.1645 },

    // Oceania & Africa
    { name: "Sydney", zh: "悉尼", cc: "AU", country: "Australia", countryZh: "澳大利亚", lat: -33.8688, lon: 151.2093 },
    { name: "Melbourne", zh: "墨尔本", cc: "AU", country: "Australia", countryZh: "澳大利亚", lat: -37.8136, lon: 144.9631 },
    { name: "Brisbane", zh: "布里斯班", cc: "AU", country: "Australia", countryZh: "澳大利亚", lat: -27.4698, lon: 153.0251 },
    { name: "Perth", zh: "珀斯", cc: "AU", country: "Australia", countryZh: "澳大利亚", lat: -31.9505, lon: 115.8605 },
    { name: "Auckland", zh: "奥克兰", cc: "NZ", country: "New Zealand", countryZh: "新西兰", lat: -36.8485, lon: 174.7633 },
    { name: "Wellington", zh: "惠灵顿", cc: "NZ", country: "New Zealand", countryZh: "新西兰", lat: -41.2865, lon: 174.7762 },
    { name: "Queenstown", zh: "皇后镇", cc: "NZ", country: "New Zealand", countryZh: "新西兰", lat: -45.0312, lon: 168.6626 },
    { name: "Suva", zh: "苏瓦", cc: "FJ", country: "Fiji", countryZh: "斐济", lat: -18.1416, lon: 178.4419 },
    { name: "Cairo", zh: "开罗", cc: "EG", country: "Egypt", countryZh: "埃及", lat: 30.0444, lon: 31.2357 },
    { name: "Alexandria", zh: "亚历山大", cc: "EG", country: "Egypt", countryZh: "埃及", lat: 31.2001, lon: 29.9187 },
    { name: "Johannesburg", zh: "约翰内斯堡", cc: "ZA", country: "South Africa", countryZh: "南非", lat: -26.2041, lon: 28.0473 },
    { name: "Cape Town", zh: "开普敦", cc: "ZA", country: "South Africa", countryZh: "南非", lat: -33.9249, lon: 18.4241 },
    { name: "Nairobi", zh: "内罗毕", cc: "KE", country: "Kenya", countryZh: "肯尼亚", lat: -1.2921, lon: 36.8219 },
    { name: "Casablanca", zh: "卡萨布兰卡", cc: "MA", country: "Morocco", countryZh: "摩洛哥", lat: 33.5731, lon: -7.5898 },
    { name: "Marrakesh", zh: "马拉喀什", cc: "MA", country: "Morocco", countryZh: "摩洛哥", lat: 31.6295, lon: -7.9811 },
    { name: "Lagos", zh: "拉各斯", cc: "NG", country: "Nigeria", countryZh: "尼日利亚", lat: 6.5244, lon: 3.3792 },
    { name: "Addis Ababa", zh: "亚的斯亚贝巴", cc: "ET", country: "Ethiopia", countryZh: "埃塞俄比亚", lat: 9.0320, lon: 38.7469 },
    { name: "Tunis", zh: "突尼斯", cc: "TN", country: "Tunisia", countryZh: "突尼斯", lat: 36.8065, lon: 10.1815 },
    { name: "Accra", zh: "阿克拉", cc: "GH", country: "Ghana", countryZh: "加纳", lat: 5.6037, lon: -0.1870 }
];

function coordsString(city) {
    return Number(city.lat).toFixed(4) + "," + Number(city.lon).toFixed(4);
}

function countries() {
    var seen = {};
    var out = [];
    for (var i = 0; i < CITIES.length; ++i) {
        var c = CITIES[i];
        if (!seen[c.cc]) {
            seen[c.cc] = {
                code: c.cc,
                name: c.country,
                zh: c.countryZh || c.country,
                count: 0
            };
            out.push(seen[c.cc]);
        }
        seen[c.cc].count++;
    }
    return out;
}

function searchCities(query, countryCode) {
    var ccFilter = String(countryCode || "").trim().toUpperCase();
    var q = String(query || "").trim().toLowerCase();
    var out = [];
    for (var i = 0; i < CITIES.length; ++i) {
        var c = CITIES[i];
        if (ccFilter.length > 0 && c.cc !== ccFilter)
            continue;
        if (!q || c.name.toLowerCase().indexOf(q) !== -1 || c.zh.indexOf(q) !== -1 || c.country.toLowerCase().indexOf(q) !== -1 || (c.countryZh && c.countryZh.indexOf(q) !== -1) || c.cc.toLowerCase() === q)
            out.push(c);
    }
    return out;
}

function findByCoords(coords) {
    var clean = String(coords || "").trim();
    if (clean.indexOf(",") === -1)
        return null;
    var parts = clean.split(",");
    var lat = parseFloat(parts[0]);
    var lon = parseFloat(parts[1]);
    if (isNaN(lat) || isNaN(lon))
        return null;
    for (var i = 0; i < CITIES.length; ++i) {
        if (Math.abs(CITIES[i].lat - lat) < 0.01 && Math.abs(CITIES[i].lon - lon) < 0.01)
            return CITIES[i];
    }
    return null;
}
